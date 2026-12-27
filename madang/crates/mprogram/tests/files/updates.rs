//! A new version of a module that is in use, put there as a file: what the start refuses, what it changes in the old
//! records, and what it says. `docs/UPDATES.md` has the rules.
use crate::common::{GIFT, SAMPLES};
use mbase::crypto::{sha256, to_hex};
use mbase::{Clock, Date, DateTime, Dec, Res};
use mkernel::{Ctx, Db, Domain, Tx, Value, field, vals};
use mpackage::declare::Base;
use mpackage::store::{self, APPROVALS, FOLDER};
use mprogram::standard;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const LINE: &str = "samples.gift_line";
const DATE: &str = "  field done_date date \"보낸 날\" readonly no_copy\n";
const TOTAL: &str = "= sum(each l in line_ids: l.quantity)";
const USER: &str =
    "  allow samples.user read, create, write, delete where company_id in my_companies\n";
const ONLY: &str = "  only write, delete where state == \"draft\"\n";
const GUARD: &str = "guard on samples.gift_line when product_id, quantity\n";

/// All that a start may write.
const FILES: [&str; 3] = ["snapshot", "wal", APPROVALS];

type Changes<'c> = &'c [(&'c str, &'c str)];

fn new_folder(name: &str) -> PathBuf {
    let folder = PathBuf::from(format!("{}/updates-{name}", env!("CARGO_TARGET_TMPDIR")));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(folder.join(FOLDER)).unwrap();
    folder
}

/// As the program does it. `text` is a file that the administrator allows with this start.
fn open(folder: &Path, text: Option<&str>) -> Res<Db> {
    let names = standard::names_of(standard::MODULES)?;
    let base = Base {
        modules: standard::MODULES,
        names: &names,
    };
    let mut wanted = Vec::new();
    if let Some(text) = text {
        fs::write(folder.join(FOLDER).join("samples.mod"), text)?;
        wanted.push(("samples".to_string(), to_hex(&sha256(text.as_bytes()))));
    }
    let loaded = store::load(&base, folder, &wanted)?;
    loaded.approvals.save(folder)?;
    let clock = Clock::fixed(DateTime::from_secs(1_798_070_400)?);
    let db = Db::open(folder, loaded.registry, clock);
    if db.is_err() {
        loaded.approvals.put_back(folder)?;
    }
    db
}

fn told(db: &Db) -> String {
    let news: Vec<String> = db.news().iter().map(|note| note.to_string()).collect();
    news.join("\n")
}

fn run<T, F: FnOnce(&mut Tx) -> Res<T>>(db: &mut Db, work: F) -> T {
    db.run(&Ctx::system(), work).unwrap()
}

/// Three gifts with 2.5, 3 and 4.123456 of something. The second one is cancelled. All of them have a date.
fn fill(tx: &mut Tx) -> Res<()> {
    let partner = tx.create("res.partner", vals! { "name" => "견본 손님" })?;
    let goods = vals! { "name" => "견본품", "is_stocked" => true };
    let goods = tx.create("product.product", goods)?;
    for (state, quantity) in [("draft", "2.5"), ("cancelled", "3"), ("draft", "4.123456")] {
        let gift = tx.create(GIFT, vals! { "partner_id" => partner })?;
        let quantity = Dec::parse(quantity)?;
        let line = vals! { "gift_id" => gift, "product_id" => goods, "quantity" => quantity };
        tx.create(LINE, line)?;
        let more = vals! { "state" => state, "done_date" => Date::EPOCH };
        tx.write(GIFT, &[gift], more)?;
    }
    Ok(())
}

/// A folder of its own with the first version in use, and with `prepare` done to it.
fn used<F: FnOnce(&mut Tx) -> Res<()>>(name: &str, prepare: F) -> PathBuf {
    // Tests may run in one process or in one for each.
    static FIRST: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
    let first = FIRST.get_or_init(|| {
        let folder = new_folder(&format!("first-{}", std::process::id()));
        run(&mut open(&folder, Some(SAMPLES)).unwrap(), fill);
        let files = bytes(&folder);
        fs::remove_dir_all(&folder).unwrap();
        files
    });
    let folder = new_folder(name);
    for (file, bytes) in FILES.iter().zip(first) {
        fs::write(folder.join(file), bytes).unwrap();
    }
    fs::write(folder.join(FOLDER).join("samples.mod"), SAMPLES).unwrap();
    run(&mut open(&folder, None).unwrap(), prepare);
    folder
}

fn version(changes: Changes<'_>) -> String {
    let mut text = SAMPLES.replace("version 1.0.0", "version 1.1.0");
    for (old, new) in changes {
        assert!(text.contains(old), "{old}");
        text = text.replace(old, new);
    }
    text
}

fn bytes(folder: &Path) -> Vec<Vec<u8>> {
    FILES
        .iter()
        .map(|file| fs::read(folder.join(file)).unwrap())
        .collect()
}

/// Why the new version doesn't start. Nothing has happened then, and the old one goes on.
fn refused(name: &str, changes: Changes<'_>) -> String {
    let folder = used(name, |_| Ok(()));
    let before = bytes(&folder);
    let error = open(&folder, Some(&version(changes))).err();
    let error = error.unwrap().to_string();
    assert!(bytes(&folder) == before, "{name} has changed the files");
    fs::write(folder.join(FOLDER).join("samples.mod"), SAMPLES).unwrap();
    let mut db = open(&folder, None).unwrap();
    assert!(db.news().is_empty(), "{:?}", db.news());
    assert_eq!(run(&mut db, |tx| tx.count(GIFT, Domain::All)), 3);
    error
}

/// Whoever starts it once more hears nothing new, and the kernel finds nothing wrong with the records.
fn started(folder: &Path, changes: Changes<'_>) -> (Db, String) {
    let db = open(folder, Some(&version(changes))).unwrap();
    let news = told(&db);
    drop(db);
    let before = bytes(folder);
    let mut db = open(folder, None).unwrap();
    assert!(db.news().is_empty(), "{:?}", db.news());
    assert!(bytes(folder) == before);
    if !news.contains("지키기") {
        db.audit().unwrap();
    }
    (db, news)
}

fn update(name: &str, changes: Changes<'_>) -> (Db, String) {
    started(&used(name, |_| Ok(())), changes)
}

/// Of the gifts in the order in which they were made.
fn all(db: &mut Db, path: &str) -> Vec<Value> {
    run(db, |tx| {
        let mut ids = tx.search(GIFT, Domain::All)?;
        ids.sort();
        ids.iter().map(|id| tx.get(GIFT, *id, path)).collect()
    })
}

fn has(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(text.contains(part), "{part} is not in: {text}");
    }
}

#[test]
fn what_would_lose_values_does_not_start() {
    let text = refused("renamed", &[("done_date", "sent_date")]);
    has(&text, &["samples.gift.done_date", "값이 남아 있습니다"]);
    let text = refused("no-model", &[(LINE, "samples.gift_row")]);
    has(&text, &["저장된 모델 samples.gift_line"]);
    let other = "  field done_date text \"보낸 날\" readonly no_copy\n";
    let unset = ("    set this.done_date = today\n", "");
    has(
        &refused("other-type", &[(DATE, other), unset]),
        &["저장 형식이 date에서 text"],
    );
    let old = "  field partner_id link res.partner \"받는 곳\"";
    let to_user = "  field partner_id link res.users \"받는 곳\"";
    has(
        &refused("other-target", &[(old, to_user)]),
        &["저장 형식이 one res.partner에서 one res.users"],
    );
}

#[test]
fn a_choice_that_is_used_stays() {
    let gone: Changes<'_> = &[
        ("    cancelled \"취소\"\n", ""),
        ("  track state except cancelled\n", "  track state\n"),
    ];
    let text = refused("option", gone);
    has(&text, &["견본의 '상태'", "'cancelled'", "1건"]);
    let folder = used("option-free", |tx| {
        let ids = tx.search(GIFT, field("state").eq("cancelled"))?;
        tx.write(GIFT, &ids, vals! { "state" => "draft" })
    });
    assert_eq!(started(&folder, gone).1, "");
    // The place that the module has made keeps the option that the module added to the places of the program.
    let text = refused(
        "option-of-others",
        &[
            (
                "extend stock.location\n  option kind samples \"견본\"\n",
                "extend stock.location\n  option kind samples_new \"견본\"\n",
            ),
            ("  kind: \"samples\"\n", "  kind: \"samples_new\"\n"),
        ],
    );
    has(&text, &["'samples'", "1건"]);
}

#[test]
fn fewer_digits_need_values_that_fit() {
    let fewer = [("number(6) \"수량\"", "number(1) \"수량\"")];
    has(
        &refused("digits", &fewer),
        &["견본 품목의 '수량'", "자릿수", "1건"],
    );
    let folder = used("digits-fit", |tx| {
        let ids = tx.search(LINE, field("quantity").gt(4))?;
        tx.write(LINE, &ids, vals! { "quantity" => 4 })
    });
    assert_eq!(started(&folder, &fewer).1, "");
}

#[test]
fn what_is_required_or_alone_has_to_be_so_already() {
    let more = |rest: &str| format!("{DATE}  field memo text \"메모\"{rest}\n");
    let required = more(" required");
    has(
        &refused("required", &[(DATE, &required)]),
        &["견본의 '메모'", "3건", "default"],
    );
    let account = "  field account_id link account.account \"판촉비 계정\"";
    let now_required = format!("{account} required");
    let folder = used("now-required", |tx| {
        let id = tx.search(GIFT, field("state").eq("cancelled"))?;
        tx.write(GIFT, &id, vals! { "account_id" => Value::Null })
    });
    let before = bytes(&folder);
    let error = open(&folder, Some(&version(&[(account, &now_required)]))).err();
    has(
        &error.unwrap().to_string(),
        &["견본의 '판촉비 계정'", "1건"],
    );
    assert!(bytes(&folder) == before);
    let order = "  order \"id desc\"\n";
    let unique = format!("{order}  unique partner_id \"받는 곳마다 하나입니다.\"\n");
    has(
        &refused("unique", &[(order, &unique)]),
        &["3건", "받는 곳마다 하나입니다."],
    );
    let filled = more(" required default \"없음\"");
    let (mut db, news) = update("default", &[(DATE, &filled)]);
    assert_eq!(news, "");
    assert_eq!(all(&mut db, "memo"), vec![Value::from("없음"); 3]);
}

#[test]
fn a_formula_counts_for_old_records_too() {
    let (mut db, news) = update("formula", &[(TOTAL, &format!("{TOTAL} + 100"))]);
    has(&news, &["견본의 '모두'", "3건", "2.5 → 102.5", "3 → 103"]);
    let total = |text: &str| Value::Dec(Dec::parse(text).unwrap());
    let sums = ["102.5", "103", "104.123456"].map(total);
    assert_eq!(all(&mut db, "total_quantity"), sums);

    let date = "  field done_date date \"보낸 날\" = this.other_date\n  field other_date date \"다른 날\"\n";
    let unset = ("    set this.done_date = today\n", "");
    let (mut db, news) = update("now-formula", &[(DATE, date), unset]);
    has(&news, &["견본의 '보낸 날'", "3건", "1970-01-01 → "]);
    assert_eq!(all(&mut db, "done_date"), vec![Value::Null; 3]);

    // Not a word of a new one.
    let twice = format!("{DATE}  field twice number(6) \"두 배\" = this.total_quantity * 2\n");
    let (mut db, news) = update("new-formula", &[(DATE, &twice)]);
    assert_eq!(news, "");
    let sums = ["5", "6", "8.246912"].map(total);
    assert_eq!(all(&mut db, "twice"), sums);
}

#[test]
fn a_formula_that_fails_on_old_records_does_not_start() {
    let by_zero = format!("{DATE}  field part number(6) \"몫\" = 1 / (this.total_quantity - 3)\n");
    let text = refused("new-fails", &[(DATE, &by_zero)]);
    has(&text, &["samples.gift.part", "#2"]);
    let text = refused("now-fails", &[(TOTAL, "= 1 / (count(this.line_ids) - 1)")]);
    has(&text, &["samples.gift.total_quantity"]);
}

#[test]
fn old_records_may_break_a_new_guard() {
    let rule = "  require this.quantity > 0 else \"'수량'은 0보다 커야 합니다.\"\n";
    let strict = "  require this.quantity > 3 else \"셋보다 많아야 합니다.\"\n";
    let (mut db, news) = update("guard", &[(rule, strict)]);
    has(&news, &["견본 품목", "2건", "셋보다 많아야 합니다."]);
    let set = |db: &mut Db, quantity: i64| {
        db.run(&Ctx::system(), |tx| {
            let line = tx.search(LINE, field("quantity").lt(3))?;
            tx.write(LINE, &line, vals! { "quantity" => quantity })
        })
    };
    assert!(set(&mut db, 1).is_err());
    set(&mut db, 5).unwrap();

    let broken = "  require 1 / (this.quantity - 3) > -100 else \"몫\"\n";
    let text = update("guard-divides", &[(rule, broken)]).1;
    has(&text, &["견본 품목", "1건"]);
}

#[test]
fn a_new_reaction_is_not_for_the_past() {
    let more = format!(
        "{DATE}  field memo text \"메모\" default \"처음\"\n  field seen integer \"본 수\"\n"
    );
    let react = format!(
        "react on samples.gift when memo, total_quantity\n  set this.seen = this.seen + 1\n\n{GUARD}"
    );
    let changes: Changes<'_> = &[
        (DATE, &more),
        (GUARD, &react),
        (TOTAL, "= sum(each l in line_ids: l.quantity) + 1"),
    ];
    let (mut db, news) = update("react", changes);
    has(&news, &["3건을 다시 셈했습니다"]);
    assert_eq!(all(&mut db, "seen"), vec![Value::Int(0); 3]);
    run(&mut db, |tx| {
        let ids = tx.search(GIFT, Domain::All)?;
        tx.write(GIFT, &ids, vals! { "memo" => "다음" })
    });
    assert_eq!(all(&mut db, "seen"), vec![Value::Int(1); 3]);
}

#[test]
fn first_records_and_numbers_stay_and_are_named() {
    let account = "seed promotion account.account\n  code: \"SMP-EXP\"\n";
    let other = "seed gifts account.account\n  code: \"SMP-NEW\"\n";
    let changes: Changes<'_> = &[
        (account, other),
        ("default seed.promotion", "default seed.gifts"),
        ("SG{yy}-", "GIFT{yy}-"),
        // A new field may start with a new first record.
        (
            DATE,
            "  field done_date date \"보낸 날\" readonly no_copy\n  field second_id link account.account \"둘째\" default seed.gifts\n",
        ),
    ];
    let (mut db, news) = update("seeds", changes);
    has(
        &news,
        &["samples.promotion", "samples.gift.name", "SG{yy}-"],
    );
    let codes = ["SMP-EXP", "SMP-NEW"].map(|code| {
        run(&mut db, |tx| {
            tx.count("account.account", field("code").eq(code))
        })
    });
    assert_eq!(codes, [1, 1]);
    assert_eq!(
        all(&mut db, "second_id.code"),
        vec![Value::from("SMP-NEW"); 3]
    );
    run(&mut db, |tx| {
        let partner = tx.search("res.partner", field("name").eq("견본 손님"))?;
        let gift = tx.create(GIFT, vals! { "partner_id" => partner[0] })?;
        assert!(tx.text(GIFT, gift, "name")?.starts_with("SG"));
        Ok(())
    });
}

/// The rules for the gifts, and whether they are on.
fn rules(db: &mut Db) -> Vec<(String, bool)> {
    run(db, |tx| {
        let every = field("active").eq(true).or(field("active").eq(false));
        let mut found = Vec::new();
        for id in tx.search("ir.access", every.and(field("model").eq(GIFT)))? {
            let key = tx.text("ir.access", id, "key")?;
            found.push((key, tx.flag("ir.access", id, "active")?));
        }
        found.sort();
        Ok(found)
    })
}

fn switch_off(tx: &mut Tx, key: &str) -> Res<()> {
    let id = tx.search("ir.access", field("key").eq(key))?;
    assert_eq!(id.len(), 1, "{key}");
    tx.write("ir.access", &id, vals! { "active" => false })
}

fn state(db: &mut Db, key: &str) -> Option<bool> {
    let rules = rules(db);
    rules.iter().find(|(known, _)| known == key).map(|it| it.1)
}

#[test]
fn a_right_that_is_off_stays_off() {
    let all_of_it = "samples.gift/samples.user/crud";
    let key = {
        let mut db = open(&used("rights-look", |_| Ok(())), None).unwrap();
        let rules = rules(&mut db);
        let found = rules.iter().find(|(key, _)| key.contains("/samples.user/"));
        found.unwrap().0.clone()
    };
    assert_eq!(key.len(), all_of_it.len());
    let off = |name: &str| used(name, |tx| switch_off(tx, &key));

    // The same rule in another version.
    let (mut db, news) = started(&off("rights-same"), &[]);
    assert_eq!((state(&mut db, &key), news.as_str()), (Some(false), ""));

    let fewer = USER.replace(", delete", "");
    let (mut db, news) = started(&off("rights-fewer"), &[(USER, &fewer)]);
    let own = |db: &mut Db| {
        let rules = rules(db).into_iter();
        let own = rules.filter(|(key, _)| key.contains("/samples.user/"));
        own.map(|it| it.1).collect::<Vec<bool>>()
    };
    assert_eq!(own(&mut db), [false]);
    has(&news, &["꺼 둔 채로", "samples.gift/samples.user/"]);

    // The rule that was off was the first of two with the same letters, and it goes.
    let second = USER.replace("company_id in my_companies", "state == \"draft\"");
    let two = format!("{USER}{second}");
    let folder = off("rights-two");
    let (db, _) = started(&folder, &[(USER, &two)]);
    drop(db);
    let mut db = open(&folder, None).unwrap();
    assert_eq!(own(&mut db), [false, false]);
    run(&mut db, |tx| {
        let id = tx.search(
            "ir.access",
            field("key")
                .eq(format!("{key}#2"))
                .and(field("active").eq(false)),
        )?;
        tx.write("ir.access", &id, vals! { "active" => true })
    });
    drop(db);
    let (mut db, _) = started(&folder, &[(USER, &second)]);
    assert_eq!(own(&mut db), [true]);
}

#[test]
fn a_limit_that_has_changed_comes_on_again() {
    let mut db = open(&used("limit-look", |_| Ok(())), None).unwrap();
    let rules = rules(&mut db);
    drop(db);
    let key = &rules.iter().find(|(key, _)| key.contains("/*/")).unwrap().0;
    let folder = used("limit", |tx| switch_off(tx, key));
    let (mut db, news) = started(&folder, &[]);
    assert_eq!((state(&mut db, key), news.as_str()), (Some(false), ""));
    drop(db);
    let other = ONLY.replace("== \"draft\"", "!= \"done\"");
    let (mut db, news) = started(&folder, &[(ONLY, &other)]);
    assert_eq!(state(&mut db, key), Some(true));
    has(&news, &["켭니다", key.as_str()]);
}

fn included(db: &mut Db, code: &str) -> Vec<String> {
    run(db, |tx| {
        let group = tx.find("res.groups", field("code").eq(code))?.unwrap();
        let mut found = Vec::new();
        for other in tx.links("res.groups", group, "implied_ids")? {
            found.push(tx.text("res.groups", other, "code")?);
        }
        found.sort();
        Ok(found)
    })
}

#[test]
fn a_group_loses_what_the_module_no_longer_gives_it() {
    let old = "group samples.user \"견본 담당\" includes stock.user\n";
    let new = "group samples.user \"견본 담당\"\n";
    let add = |tx: &mut Tx| {
        let id = |code: &str, tx: &mut Tx| tx.find("res.groups", field("code").eq(code));
        let own = id("samples.user", tx)?.unwrap();
        let mut all = tx.links("res.groups", own, "implied_ids")?;
        all.push(id("purchase.user", tx)?.unwrap());
        tx.write("res.groups", &[own], vals! { "implied_ids" => all })
    };
    let (mut db, news) = started(&used("includes", add), &[(old, new)]);
    assert_eq!(included(&mut db, "samples.user"), ["purchase.user"]);
    has(&news, &["samples.user에서 stock.user"]);

    // A ledger from before these notes.
    let folder = used("includes-unknown", |tx| {
        add(tx)?;
        let notes = field("key").starts_with("includes/");
        let notes = tx.search("ir.setting", notes)?;
        tx.delete("ir.setting", &notes)
    });
    let (mut db, news) = started(&folder, &[(old, new)]);
    assert_eq!(
        included(&mut db, "samples.user"),
        ["purchase.user", "stock.user"]
    );
    has(&news, &["직접 고칠 것", "stock.user", "purchase.user"]);
}

#[test]
fn a_group_that_is_gone_is_named_with_its_people() {
    let folder = used("no-group", |tx| {
        let group = tx.find("res.groups", field("code").eq("samples.manager"))?;
        let user =
            vals! { "name" => "담당", "login" => "keeper", "group_ids" => vec![group.unwrap()] };
        tx.create("res.users", user).map(|_| ())
    });
    let (mut db, news) = started(&folder, &[("samples.manager", "samples.boss")]);
    has(&news, &["그룹 samples.manager", "1명"]);
    let left = field("model")
        .eq(GIFT)
        .and(field("group_id.code").eq("samples.manager"));
    assert_eq!(run(&mut db, |tx| tx.count("ir.access", left)), 0);
}

/// A ledger from before the kernel noted files. Nobody can say then what is new, so it says what it sees and goes on.
#[test]
fn the_first_start_that_takes_notes_refuses_nothing() {
    let forget = |tx: &mut Tx| {
        let notes = tx.search("ir.setting", field("key").starts_with("module/"))?;
        assert_eq!(notes.len(), 1);
        tx.delete("ir.setting", &notes)
    };
    let folder = used("no-notes", forget);
    let mut db = open(&folder, None).unwrap();
    assert!(db.news().is_empty(), "{:?}", db.news());
    assert!(run(&mut db, |tx| tx.setting("module/samples")).is_some());
    drop(db);
    let folder = used("no-notes-option", forget);
    let gone: Changes<'_> = &[
        ("    cancelled \"취소\"\n", ""),
        ("  track state except cancelled\n", "  track state\n"),
    ];
    let db = open(&folder, Some(&version(gone))).unwrap();
    has(&told(&db), &["'cancelled'", "1건"]);
}

/// All of them together are far more than one transaction of a user may do.
#[test]
fn many_old_records_do_not_count_together() {
    let folder = used("many", |tx| {
        let partner = tx.search("res.partner", field("name").eq("견본 손님"))?;
        for _ in 0..3000 {
            tx.create(GIFT, vals! { "partner_id" => partner[0] })?;
        }
        Ok(())
    });
    let sum = format!("{TOTAL} + 1 + 1 + 1 + 1");
    let news = started(&folder, &[(TOTAL, &sum)]).1;
    has(&news, &["3003건을 다시 셈했습니다"]);
}

#[test]
fn a_right_that_went_to_another_group_and_is_off_does_not_come_on() {
    let folder = used("rights-moved", |tx| {
        let every = Domain::Or(vec![field("active").eq(true), field("active").eq(false)]);
        let is_it = field("key").starts_with("samples.gift/samples.user/");
        let rule = tx.find("ir.access", every.and(is_it))?.unwrap();
        let other = tx.find("res.groups", field("code").eq("purchase.user"))?;
        let vals = vals! { "group_id" => other.unwrap(), "active" => false };
        tx.write("ir.access", &[rule], vals)
    });
    let (mut db, _) = started(&folder, &[]);
    let rules = rules(&mut db);
    let own = rules
        .iter()
        .filter(|(key, _)| key.starts_with("samples.gift/samples.user/"));
    assert_eq!(own.map(|it| it.1).collect::<Vec<bool>>(), [false]);
}

#[test]
fn the_log_has_no_values_and_a_secret_one_is_not_shown() {
    let twice = format!("{TOTAL} * 2");
    let folder = used("quiet", |_| Ok(()));
    let db = open(&folder, Some(&version(&[(TOTAL, &twice)]))).unwrap();
    let note = db.news().iter().find(|note| note.count == 3).unwrap();
    assert!(!note.text.contains("2.5"), "{}", note.text);
    assert!(note.to_string().contains("2.5 → 5"), "{note}");
    drop(db);
    let secret = format!("{TOTAL} * 2\n    only_for samples.manager");
    let folder = used("quiet-secret", |_| Ok(()));
    let db = open(&folder, Some(&version(&[(TOTAL, &secret)]))).unwrap();
    let text = told(&db);
    assert!(text.contains("3건") && text.contains("#1"), "{text}");
    assert!(!text.contains("2.5"), "{text}");
}

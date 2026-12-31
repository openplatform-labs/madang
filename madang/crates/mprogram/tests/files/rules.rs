//! What rules can say, and what they can't find out.
use crate::common::{GIFT, SAMPLES, START, changed, faults, load, shop};
use mbase::{Dec, Error, Json, Res};
use mkernel::{Cmd, Ctx, Outcome, Task, Tx, Vals, vals};
use mui::App;
use mui::testing::{Browser, open_with, user};

const VISITS: &str = include_str!("visits.mod");
const VISIT: &str = "visits.visit";

fn app() -> (App, i64) {
    let (registry, views) = load(&[VISITS]).unwrap_or_else(|_| panic!("{}", faults(&[VISITS])));
    let app = open_with(registry, views, None).unwrap();
    let clerk = user(&app, "clerk", &["visits.user"]).unwrap();
    (app, clerk)
}

fn visit(tx: &mut Tx, partner: i64, minutes: i64) -> Res<i64> {
    let note = vals! { "name" => "하나", "number" => 1 };
    let notes = vec![Cmd::Create(note)];
    tx.create(
        VISIT,
        vals! { "name" => "만남", "partner_id" => partner, "minutes" => minutes, "note_ids" => notes },
    )
}

fn refused<T: std::fmt::Debug>(result: Result<T, Error>) -> String {
    result.unwrap_err().user_message()
}

#[test]
fn a_button_asks_finds_and_makes() {
    let (app, clerk) = app();
    let (partner, first) = app
        .run(&Ctx::system(), |tx: &mut Tx| {
            let partner = tx.create("res.partner", vals! { "name" => "손님" })?;
            visit(tx, partner, 90)?;
            Ok((partner, visit(tx, partner, 20)?))
        })
        .unwrap();
    app.run(&Ctx::user(clerk), |tx: &mut Tx| {
        assert_eq!(tx.dec(VISIT, first, "hours")?, Dec::parse("0.33")?);
        assert_eq!(tx.dec(VISIT, first, "rate")?, Dec::parse("0.5")?);
        assert_eq!(tx.date(VISIT, first, "day")?, Some(tx.today()));
        assert_eq!(tx.text(VISIT, first, "kind")?, "first_time");
        Ok(())
    })
    .unwrap();
    let ask = |answers: Vals| {
        app.run(&Ctx::user(clerk), |tx: &mut Tx| {
            let shown = tx.run_action(VISIT, "again", &[first], &Vals::new())?;
            let Outcome::Dialog { mut args, .. } = shown else {
                panic!("{shown:?}");
            };
            for name in ["reason", "minutes"] {
                args.put(name, answers.value(name));
            }
            tx.run_action(VISIT, "again_confirm", &[first], &args)
        })
    };
    assert_eq!(
        refused(ask(vals! { "minutes" => 500 })),
        "'까닭'을(를) 적으십시오."
    );
    ask(vals! { "minutes" => 500, "reason" => "견적" }).unwrap();
    app.run(&Ctx::system(), |tx: &mut Tx| {
        let next = tx.link(VISIT, first, "next_id")?.unwrap();
        assert_eq!(tx.int(VISIT, next, "minutes")?, 90);
        assert_eq!(tx.text(VISIT, next, "reason")?, "견적");
        assert_eq!(tx.links(VISIT, next, "note_ids")?.len(), 1);
        assert_eq!(tx.text(VISIT, first, "kind")?, "again");
        assert_eq!(tx.int("res.partner", partner, "visits_count")?, 3);
        Ok(())
    })
    .unwrap();
}

#[test]
fn a_reaction_follows_every_change() {
    let (app, _) = app();
    app.run(&Ctx::system(), |tx: &mut Tx| {
        let partner = tx.create("res.partner", vals! { "name" => "손님" })?;
        assert_eq!(tx.link("res.partner", partner, "visits_last_id")?, None);
        tx.set("res.partner", partner, "active", false)?;
        let last = tx.link("res.partner", partner, "visits_last_id")?.unwrap();
        assert_eq!(tx.text(VISIT, last, "name")?, "거래를 멈춤");
        Ok(())
    })
    .unwrap();
}

#[test]
fn a_guard_looks_at_the_lines_too() {
    let (app, _) = app();
    let write = |number: i64| {
        app.run(&Ctx::system(), |tx: &mut Tx| {
            let partner = tx.create("res.partner", vals! { "name" => "손님" })?;
            let made = visit(tx, partner, 5)?;
            let notes = tx.links(VISIT, made, "note_ids")?;
            tx.write("visits.note", &notes, vals! { "number" => number })
        })
    };
    write(10).unwrap();
    assert_eq!(refused(write(0)), "'차례'는 1부터입니다.");
    assert_eq!(refused(write(11)), "차례가 너무 큽니다.");
}

#[test]
fn the_screens_of_a_module_work_like_all_others() {
    let shop = shop(SAMPLES);
    let mut page = Browser::of(&shop.app, shop.clerk).unwrap();
    page.visit(&format!("form/{GIFT}/{}", shop.gift)).unwrap();
    let form = Json::Arr(page.components("main").to_vec()).to_string();
    assert!(form.contains("보내기"), "{form}");
    // It has its name, but it belongs to the dialog.
    assert!(!form.contains("send_confirm"), "{form}");
    // Only the manager sees the account.
    assert!(!form.contains("판촉비 계정"), "{form}");
    page.press("main", "run_send", "action", &[]).unwrap();
    let shown = page.data("dialog", "").to_string();
    for part in ["견본품", "2 "] {
        assert!(shown.contains(part), "{shown}");
    }
    assert!(
        !shown.contains("1250") && !shown.contains("1,250"),
        "{shown}"
    );
    page.press("dialog", "run_send_confirm", "action", &[])
        .unwrap();
    assert!(!page.has("dialog"), "{}", page.data("dialog", "/notice"));
    assert_eq!(page.notice(), "견본을 보냈습니다.");
    assert_eq!(shop.stock(), (10, 12_500));
}

/// The button takes the goods in again, for what they have cost and `more`.
fn returned(more: &str) -> String {
    let text = changed(
        "    stock.transfer(out,\n",
        "    let went = stock.transfer(out,\n",
    );
    let text = text.replace(
        "  uses stock.transfer\n",
        "  uses stock.transfer, stock.cost\n",
    );
    let end = "    set this.state = \"done\"\n";
    let back = format!(
        "    private
      let total = stock.cost(went)
      stock.transfer(in,
        warehouse: this.warehouse_id,
        place: seed.outside,
        counter: this.account_id,
        origin: this.name,
        set: (samples_gift_id: this),
        lines: each l in this.line_ids: (product: l.product_id, quantity: 1, unit: l.product_id.unit_id, amount: {more}))
"
    );
    text.replace(end, &format!("{back}{end}"))
}

#[test]
fn a_hidden_amount_goes_where_nobody_sees_it() {
    let shop = shop(&returned("total + 100"));
    shop.send().unwrap();
    assert_eq!(shop.stock(), (11, 15_100));
}

#[test]
fn a_refusal_does_not_tell_the_hidden_amount() {
    for more in ["total / (1 - 1)", "total * (0 - 1)", "total + (0 - 1)"] {
        let shop = shop(&returned(more));
        let text = refused(shop.send());
        assert!(text.starts_with("숨은 금액에는"), "{more}: {text}");
        assert_eq!(shop.stock(), (12, 15_000), "{more}");
    }
}

/// Each of these would tell whether the amount is above a number, or a multiple of it, by whether the button works.
#[test]
fn whether_it_works_does_not_tell_the_hidden_amount() {
    for more in [
        "total - 2000",
        "2000 - total",
        "1 / total",
        "total * total",
        "max(total, 2000)",
        "min(total, 2000)",
        "1 / (max(total, 2000) - 2000)",
    ] {
        let all = faults(&[&returned(more)]);
        assert!(all.contains("숨은 금액에는"), "{more}: {all}");
    }
    // Rounded, and held at the limit, instead of refused.
    for (more, worth) in [
        ("total / 3", 12_500 + 833),
        ("total * 0.0001", 12_500),
        ("sum(each x in this.line_ids: total) + 1", 12_500 + 2_501),
        ("total * 999999999999999", 12_500 + 999_999_999_999),
    ] {
        let shop = shop(&returned(more));
        shop.send()
            .unwrap_or_else(|error| panic!("{more}: {error}"));
        assert_eq!(shop.stock(), (11, worth), "{more}");
    }
}

/// The rules read more than the user, so what they read must not tell what goods have cost.
#[test]
fn a_guard_does_not_get_at_the_cost_by_another_way() {
    let guard = "guard on samples.gift_line when product_id, quantity\n";
    for (model, field, test) in [
        (
            "account.move.line",
            "debit",
            "count(find account.move.line where debit > 1000) == 0",
        ),
        (
            "account.move",
            "total",
            "count(find account.move where total > 1000) == 0",
        ),
        ("account.move", "name", "first(find account.move) == empty"),
        (
            "stock.value",
            "entry_id",
            "first(find stock.value where entry_id != empty) == empty",
        ),
        ("stock.value", "quantity", "count(find stock.value) == 0"),
        (
            "product.supplierinfo",
            "price",
            "count(find product.supplierinfo where price > 1000) == 0",
        ),
        (
            "purchase.order.line",
            "unit_price",
            "count(find purchase.order.line where unit_price > 1000) == 0",
        ),
        (
            "stock.move",
            "unit_cost",
            "count(find stock.move where unit_cost > 1000) == 0",
        ),
        ("product.product", "cost", "this.product_id.cost < 1000"),
        (
            "product.product",
            "stock_value",
            "first(find product.product order \"stock_value desc\") == empty",
        ),
    ] {
        let text = changed(guard, &format!("{guard}  require {test} else \"알아냄\"\n"));
        let known = format!("  reads {model}: ");
        let text = if text.contains(&known) {
            text.replace(&known, &format!("{known}{field}, "))
        } else {
            text.replace(
                "  uses stock.transfer\n",
                &format!("{known}{field}\n  uses stock.transfer\n"),
            )
        };
        let all = faults(&[&text]);
        assert!(all.contains("아무나 볼 수 없"), "{model}.{field}: {all}");
    }
}

#[test]
fn hidden_amounts_do_not_decide_anything() {
    let text = returned("total");
    let after = "      let total = stock.cost(went)\n";
    for more in [
        "      require total > 0 else \"없음\"\n",
        "      if total > 0\n        let a = 1\n",
        "      set this.done_date = today\n",
        "      let found = first(find samples.gift where total_quantity == total)\n",
    ] {
        let all = faults(&[&text.replace(after, &format!("{after}{more}"))]);
        assert!(all.starts_with("samples → button send"), "{more}: {all}");
    }
    let out = text.replace(
        "    set this.state = \"done\"\n",
        "    set this.state = \"done\"\n    require total > 0 else \"없음\"\n",
    );
    assert!(faults(&[&out]).contains("total"));
    let open = changed(
        START,
        &format!("{START}    let a = stock.cost(this.transfer_ids)\n"),
    );
    let open = open.replace(
        "  uses stock.transfer\n",
        "  uses stock.transfer, stock.cost\n",
    );
    assert!(faults(&[&open]).contains("private"));
}

#[test]
fn broken_files_give_messages_and_never_end_the_program() {
    for text in [SAMPLES, VISITS] {
        let letters: Vec<char> = text.chars().collect();
        // Cut anywhere.
        for end in (0..letters.len()).step_by(97) {
            let part: String = letters[..end].iter().collect();
            let _ = load(&[&part]);
        }
        // A line missing, and a line twice.
        let lines: Vec<&str> = text.lines().collect();
        for skip in (0..lines.len()).step_by(3) {
            let mut less = lines.clone();
            let line = less.remove(skip);
            let _ = load(&[&less.join("\n")]);
            less.insert(skip / 2, line);
            let _ = load(&[&less.join("\n")]);
        }
    }
    let deep = format!("    require {}1 > 0 else \"가\"\n", "(".repeat(5_000));
    assert!(!faults(&[&changed(START, &deep)]).is_empty());
    let long = format!("    require {}1 > 0 else \"가\"\n", "1 + ".repeat(20_000));
    let _ = faults(&[&changed(START, &long)]);
    let ones = format!("    require {}1 > 0 else \"가\"\n", "one ".repeat(20_000));
    assert!(!faults(&[&changed(START, &ones)]).is_empty());
    let nots = format!("    require {}yes else \"가\"\n", "not ".repeat(20_000));
    assert!(!faults(&[&changed(START, &nots)]).is_empty());
}

const SECRETS: &str = r#"module secrets "비밀"
  maker madang
  version 1.0.0
  language 1
  platform 1
  summary "가진 사람만 아는 일과, 거기에 이어진 쪽지입니다."
  needs app_base

group secrets.user "비밀 담당" includes base.user

model secrets.plan "계획"
  field name text "이름" required
  field owner_id link res.users "가진 사람" required
  private_names
  allow secrets.user read, create, write, delete where owner_id == me

model secrets.note "쪽지"
  field name text "제목" required
  field plan_id link secrets.plan "계획" tracked
  allow secrets.user read, create, write, delete

menu crm notes "쪽지"

list secrets.note "쪽지" in notes
  columns name, plan_id

form secrets.note
  section main "쪽지": name, plan_id
about
  {"version": "1.0", "createSurface": {"surfaceId": "about", "catalogId": "urn:madang:catalog:1",
    "components": [{"id": "root", "component": "Column", "children": ["what"]},
      {"id": "what", "component": "Text", "text": "비밀"}]}}
"#;

/// Whoever may not read the document learns nothing of it from others that lead to it.
#[test]
fn a_file_keeps_the_names_of_its_documents_to_those_who_read_them() {
    let shown = |text: &str| {
        let (registry, views) = crate::common::load(&[text]).unwrap();
        let app = mui::testing::open_with(registry, views, None).unwrap();
        let owner = mui::testing::user(&app, "owner", &["secrets.user"]).unwrap();
        let other = mui::testing::user(&app, "other", &["secrets.user"]).unwrap();
        let (plan, note) = app
            .run(&Ctx::user(owner), |tx| {
                let plan = vals! { "name" => "합병", "owner_id" => owner };
                let plan = tx.create("secrets.plan", plan)?;
                let note = tx.create("secrets.note", vals! { "name" => "할 일" })?;
                Ok((plan, note))
            })
            .unwrap();
        app.run(&Ctx::user(owner), |tx| {
            tx.write("secrets.note", &[note], vals! { "plan_id" => plan })
        })
        .unwrap();
        [owner, other].map(|user| {
            let mut page = Browser::of(&app, user).unwrap();
            page.visit(&format!("form/secrets.note/{note}")).unwrap();
            let mut all = page.data("main", "").to_string();
            all += &Json::Arr(page.components("main").to_vec()).to_string();
            page.visit("list/secrets.note").unwrap();
            all += &page.data("main", "").to_string();
            all
        })
    };
    let [owner, other] = shown(SECRETS);
    assert!(
        owner.contains("합병") && !owner.contains("비공개"),
        "{owner}"
    );
    assert!(
        !other.contains("합병") && other.contains("비공개"),
        "{other}"
    );
    // Without the word everybody sees it, as before.
    let [_, other] = shown(&SECRETS.replace("  private_names\n", ""));
    assert!(other.contains("합병"), "{other}");
}

#[test]
fn private_names_stand_once_and_only_with_an_own_model() {
    assert_eq!(faults(&[SECRETS]), "");
    let word = "  private_names\n";
    for (old, new, wanted) in [
        (word, "  private_names\n  private_names\n", "두 번"),
        (word, "  private_names yes\n", "뒷부분을 읽을 수 없습니다"),
        // Whoever reads the note would read the name.
        (
            "  field plan_id link secrets.plan \"계획\" tracked\n",
            "  field plan_id link secrets.plan \"계획\" tracked\n  title plan_id\n",
            "이름을 아무에게나",
        ),
        (
            "group secrets",
            "extend res.partner\n  private_names\ngroup secrets",
            "쓸 수 없는 말",
        ),
    ] {
        let all = faults(&[&SECRETS.replacen(old, new, 1)]);
        assert!(!all.is_empty() && all.contains(wanted), "{new}: {all}");
    }
    let read = |text: &str| {
        mpackage::declare::read_all(&[text.to_string()])
            .unwrap()
            .remove(0)
    };
    let open = SECRETS.replace(word, "");
    let found = mpackage::compare::compare((&read(SECRETS), SECRETS), (&read(&open), &open));
    let gains: Vec<&str> = found.gains.iter().map(|gain| gain.text.as_str()).collect();
    assert!(
        gains.join("\n").contains("secrets.plan의 이름은"),
        "{gains:?}"
    );
}

/// A module file says nothing about activities, and its documents have them: with their own rights and names.
#[test]
fn a_document_of_a_file_has_something_to_do() {
    let (registry, views) = crate::common::load(&[SECRETS]).unwrap();
    let app = mui::testing::open_with(registry, views, None).unwrap();
    let owner = mui::testing::user(&app, "owner", &["secrets.user"]).unwrap();
    let other = mui::testing::user(&app, "other", &["secrets.user"]).unwrap();
    let give = |model: &str, id: i64, user: i64| {
        app.run(&Ctx::user(owner), |tx| {
            let what = "물어보기".to_string();
            let due = tx.today();
            tx.add_activity(model, id, &Task { user, what, due })
        })
    };
    let (plan, note) = app
        .run(&Ctx::user(owner), |tx| {
            let plan = vals! { "name" => "합병", "owner_id" => owner };
            let plan = tx.create("secrets.plan", plan)?;
            let note = tx.create("secrets.note", vals! { "name" => "할 일" })?;
            Ok((plan, note))
        })
        .unwrap();
    let mut page = Browser::of(&app, owner).unwrap();
    page.visit(&format!("form/secrets.note/{note}")).unwrap();
    assert!(page.component("main", "todos").is_some());
    let refused = give("secrets.plan", plan, other).unwrap_err().to_string();
    assert!(
        refused.contains("맡길 수 없습니다") && !refused.contains("합병"),
        "{refused}"
    );
    give("secrets.note", note, other).unwrap();
    let mut today = Browser::of(&app, other).unwrap();
    today.visit("home").unwrap();
    let shown = today.data("main", "/queues/own_todos").to_string();
    assert!(
        shown.contains("물어보기") && shown.contains("쪽지 할 일"),
        "{shown}"
    );
    let shown = today.data("main", "/queues/own_news").to_string();
    assert!(shown.contains("owner: 할 일을 맡김"), "{shown}");
}

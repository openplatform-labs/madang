//! Stores on the page of the modules. The browser of the administrator brings the list of a store and the files; the program
//! asks for one after the other and believes nothing that it can check.

use super::acts::{one, package, put_away, told};
use super::*;
use crate::market::choose::{There, choose, unfit};
use crate::market::list::{Entry, List};
use crate::market::{LIST, NEWEST, address, is_repository};
use crate::read::{Package, is_newer};
use mbase::crypto::{sha256, to_hex};
use mbase::{Error, Res};
use mui::{DialogSize, DialogView, Param};

pub const STORE: &str = "ir.module.store";
pub const OFFER: &str = "ir.module.offer";
/// Known from the first start on. Whoever deletes it doesn't get it again.
pub const OFFICIAL: &str = "openplatform-labs/madang-store";
const GREETED: &str = "modules.stores";
/// The answer of the dialog, and what goes with it.
const TEXT: &str = "text";
const TEXT_URL: &str = "text_url";
const TEXT_NOTE: &str = "text_note";
const STEP: &str = "step";

pub(super) const OPEN: &str = "open";
pub(super) const USED: &str = "used";
pub(super) const NEWER: &str = "newer";
pub(super) const UNFIT: &str = "unfit";
const STATES: [(&str, &str); 4] = [
    (OPEN, "넣을 수 있음"),
    (USED, "있음"),
    (NEWER, "새 버전 있음"),
    (UNFIT, "넣을 수 없음"),
];

pub(super) fn models(b: &mut Builder) -> Res<()> {
    b.model(STORE, "스토어")
        .field(
            "repo",
            text("GitHub 저장소").required().help(
                "소유자/저장소를 적으십시오. 공개 저장소여야 합니다. 맡은 사람을 믿을 때만 더하십시오.",
            ),
        )
        .field("title", text("제목").readonly())
        .field("revision", integer("목록의 개정").readonly())
        .field("read_at", datetime("목록을 읽은 때").readonly())
        // As it came. The next one must not take back what it says.
        .field("list", multiline("목록").readonly())
        .title("repo")
        .order("id")
        .unique(&["repo"], "이미 있는 스토어입니다.")
        .on_create(check_store)
        .permit(ADMINS, "crd", Domain::All)
        .action(of_admin(Action::new("read", "목록 읽기", ask_list)))
        .action(of_admin(Action::new("take_list", "받기", take_list)))
        .done()?;
    b.model(OFFER, "스토어의 모듈")
        .field(
            "store_id",
            many2one("스토어", STORE)
                .required()
                .readonly()
                .on_delete_cascade(),
        )
        .field("name", text("코드").readonly().indexed())
        .field("label", text("이름").readonly())
        .field("maker", text("제작자").readonly())
        .field("version", text("버전").readonly())
        .field("summary", text("하는 일").readonly())
        .field("permissions", multiline("필요한 권한").readonly())
        .field("needs", multiline("기대는 모듈").readonly())
        .field("versions", multiline("낸 버전").readonly())
        .field("state", choice("상태", &STATES).readonly())
        .field("why", multiline("알릴 것").readonly())
        .field("sha256", text("파일의 SHA-256").readonly())
        .title("label")
        .order("label")
        .search_by(&["label", "name", "maker"])
        .permit(ADMINS, "r", Domain::All)
        .action(
            of_admin(Action::new("fetch", "받아서 살펴보기", ask_first))
                .visible_when(field("state").eq(OPEN)),
        )
        .action(
            of_admin(Action::new("take_file", "받기", take_file))
                .visible_when(field("state").eq(OPEN)),
        )
        .done()
}

fn of_admin(action: Action) -> Action {
    action.groups(&[ADMINS]).read_only().sudo()
}

pub(super) fn dialogs(s: &mut mui::Screens) {
    let download = || Param::download(TEXT, "받는 파일").required();
    let what = "이 브라우저가 GitHub에서 받아 마당에 넘깁니다. 마당이 검사하기 전에는 아무것도 쓰지 않습니다.";
    s.dialog(
        DialogView::new("modules.list", "스토어의 목록을 받습니다", STORE)
            .note(what)
            .size(DialogSize::Small)
            .param(download())
            .run("take_list", "마당에 넘기기"),
    );
    s.dialog(
        DialogView::new("modules.file", "모듈을 받습니다", OFFER)
            .note(what)
            .size(DialogSize::Small)
            .param(download())
            .run("take_file", "마당에 넘기기"),
    );
}

fn check_store(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let repo = tx.text(STORE, *id, "repo")?;
        if !is_repository(&repo) {
            return refuse(&format!(
                "{repo}: openplatform-labs/madang-store처럼 소유자/저장소만 적으십시오."
            ));
        }
    }
    Ok(())
}

/// The store of the makers of the program, once.
pub(super) fn greet(tx: &mut Tx) -> Res<()> {
    if tx.setting(GREETED)?.is_some() {
        return Ok(());
    }
    if tx.find(STORE, field("repo").eq(OFFICIAL))?.is_none() {
        tx.create(STORE, vals! { "repo" => OFFICIAL })?;
    }
    tx.set_setting(GREETED, "1")
}

fn ask_list(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let repo = tx.text(STORE, one(ids)?, "repo")?;
    Ok(Outcome::Dialog {
        name: "modules.list".to_string(),
        args: vals! {
            TEXT_URL => address(&repo, NEWEST, LIST),
            TEXT_NOTE => format!("{repo}의 {LIST}"),
        },
    })
}

fn take_list(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let id = one(ids)?;
    let text = args.text(TEXT);
    let list = List::read(&text)?;
    if let Some(before) = list_of(tx, id)? {
        list.must_follow(&before)?;
    }
    let now = tx.now();
    let vals = vals! {
        "title" => list.title.as_str(),
        "revision" => list.revision,
        "read_at" => now,
        "list" => text,
    };
    tx.write(STORE, &[id], vals)?;
    refresh(tx)?;
    Ok(Outcome::OpenList {
        model: OFFER.to_string(),
        domain: field("store_id").eq(id),
        title: list.title,
    })
}

/// Nothing if it hasn't been read yet.
fn list_of(tx: &mut Tx, store: i64) -> Res<Option<List>> {
    let text = tx.text(STORE, store, "list")?;
    if text.is_empty() {
        return Ok(None);
    }
    List::read(&text).map(Some)
}

/// The modules that are files, as the next start will find them.
fn there(tx: &mut Tx) -> Res<Vec<There>> {
    let mut found = Vec::new();
    for one in planned(tx)? {
        let package = package(&one.text)?;
        found.push(There {
            full_name: format!("{}/{}", package.head.maker, package.head.name),
            name: package.head.name.clone(),
            version: package.head.version.clone(),
            sha256: to_hex(&sha256(one.text.as_bytes())),
            is_off: one.is_off,
        });
    }
    Ok(found)
}

/// The modules of the program itself.
fn own(tx: &mut Tx) -> Res<Vec<String>> {
    let mut names = Vec::new();
    for id in tx.search(MODEL, field("state").eq(BUILTIN))? {
        names.push(tx.text(MODEL, id, "name")?);
    }
    Ok(names)
}

fn refs(names: &[String]) -> Vec<&str> {
    names.iter().map(|name| name.as_str()).collect()
}

/// Says anew what the stores have for this program. After every list, and after every start, since the modules only change
/// with one.
pub(super) fn refresh(tx: &mut Tx) -> Res<()> {
    let there = there(tx)?;
    let own = own(tx)?;
    let own = refs(&own);
    for store in tx.search(STORE, Domain::All)? {
        // A newer program may have written it before somebody went back.
        let list = match list_of(tx, store) {
            Ok(Some(list)) => list,
            _ => continue,
        };
        let mut left = tx.search(OFFER, field("store_id").eq(store))?;
        let mut rest = list.modules.as_slice();
        while let Some(first) = rest.first() {
            let name = first.full_name();
            let count = rest.iter().take_while(|it| it.full_name() == name).count();
            let (versions, others) = rest.split_at(count);
            rest = others;
            let mut vals = offer(versions, &there, &own);
            let known = field("store_id")
                .eq(store)
                .and(field("name").eq(first.name.as_str()));
            match tx.find(OFFER, known)? {
                Some(id) => {
                    left.retain(|other| *other != id);
                    tx.write(OFFER, &[id], vals)?;
                }
                None => {
                    vals.put("store_id", store);
                    tx.create(OFFER, vals)?;
                }
            }
        }
        if !left.is_empty() {
            tx.delete(OFFER, &left)?;
        }
    }
    Ok(())
}

/// `versions` of one module, the newest last. There is at least one.
fn offer(versions: &[Entry], there: &[There], own: &[&str]) -> Vals {
    let mut fitting = versions.iter().rev().filter(|it| unfit(it, own).is_none());
    let Some(best) = fitting.next().or(versions.last()) else {
        return Vals::new();
    };
    let known = there.iter().find(|it| it.name == best.name);
    let (state, why) = match (known, unfit(best, own)) {
        (Some(known), _) => used(versions, best, known),
        (None, Some(why)) => (UNFIT, why),
        (None, None) => (OPEN, String::new()),
    };
    let lines: Vec<String> = versions
        .iter()
        .rev()
        .map(|it| match it.withdrawn.as_str() {
            "" => it.version.clone(),
            why => format!("{} 거둬들임: {why}", it.version),
        })
        .collect();
    vals! {
        "name" => best.name.as_str(),
        "label" => best.title.as_str(),
        "maker" => best.maker.as_str(),
        "version" => best.version.as_str(),
        "summary" => best.summary.as_str(),
        "permissions" => best.asks.lines().join("\n"),
        "needs" => best.needs.join("\n"),
        "versions" => lines.join("\n"),
        "state" => state,
        "why" => why,
        "sha256" => best.sha256.as_str(),
    }
}

/// What to say of a module that is there already.
fn used(versions: &[Entry], best: &Entry, known: &There) -> (&'static str, String) {
    if known.full_name != best.full_name() {
        let text = format!("이름이 같은 다른 모듈 {}이(가) 있습니다.", known.full_name);
        return (UNFIT, text);
    }
    let Some(own) = versions.iter().find(|it| it.sha256 == known.sha256) else {
        let text = format!(
            "쓰는 중인 {}은(는) 이 스토어의 것과 다른 파일입니다.",
            known.version
        );
        return (USED, text);
    };
    let mut why = Vec::new();
    if !own.withdrawn.is_empty() {
        why.push(format!(
            "쓰는 중인 {}을(를) 스토어가 거둬들였습니다. {}",
            own.version, own.withdrawn
        ));
    }
    if is_newer(&best.version, &own.version) && best.withdrawn.is_empty() {
        why.push(format!(
            "{}을(를) 쓰는 중이고 {}이(가) 있습니다. 바꾸려면 파일을 내려받아 '모듈'에서 올리십시오.",
            own.version, best.version
        ));
        return (NEWER, why.join("\n"));
    }
    (USED, why.join("\n"))
}

/// What has to be fetched for an offer: where it comes from and the entries of the list, the wanted one first.
struct Plan {
    repo: String,
    entries: Vec<Entry>,
}

fn plan(tx: &mut Tx, offer: i64) -> Res<Plan> {
    let store = tx.link(OFFER, offer, "store_id")?;
    let store = store.ok_or_else(|| Error::Bug("an offer without a store".to_string()))?;
    let repo = tx.text(STORE, store, "repo")?;
    let name = format!(
        "{}/{}",
        tx.text(OFFER, offer, "maker")?,
        tx.text(OFFER, offer, "name")?
    );
    let version = tx.text(OFFER, offer, "version")?;
    let list = list_of(tx, store)?.unwrap_or(List {
        store: String::new(),
        title: String::new(),
        revision: 0,
        modules: Vec::new(),
    });
    let Some(wanted) = list.find(&name, &version) else {
        return refuse("목록에서 없어진 모듈입니다. 목록을 다시 읽으십시오.");
    };
    let there = there(tx)?;
    if there.iter().any(|it| it.name == wanted.name) {
        return refuse(&format!("{}: 이미 있는 모듈입니다.", wanted.title));
    }
    let own = own(tx)?;
    let entries = choose(&list, wanted, &there, &refs(&own))?;
    Ok(Plan {
        repo,
        entries: entries.into_iter().cloned().collect(),
    })
}

fn ask_first(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let offer = one(ids)?;
    let plan = plan(tx, offer)?;
    // From a time when somebody stopped halfway.
    let before = gathered(tx, offer)?;
    if !before.is_empty() {
        tx.delete(MODEL, &before)?;
    }
    ask_file(&plan, 0)
}

fn ask_file(plan: &Plan, step: usize) -> Res<Outcome> {
    let entry = plan
        .entries
        .get(step)
        .ok_or_else(|| Error::Bug("no such file".to_string()))?;
    let (repository, commit) = match &entry.file.other {
        Some((repository, commit)) => (repository.as_str(), commit.as_str()),
        None => (plan.repo.as_str(), NEWEST),
    };
    let number = i64::try_from(step).map_err(|_| Error::Overflow)?;
    Ok(Outcome::Dialog {
        name: "modules.file".to_string(),
        args: vals! {
            TEXT_URL => address(repository, commit, &entry.file.path),
            TEXT_NOTE => format!(
                "{} {} ({}/{})",
                entry.title,
                entry.version,
                number.saturating_add(1),
                plan.entries.len()
            ),
            STEP => number,
        },
    })
}

/// Files that have come for this offer while others are still missing.
fn gathered(tx: &mut Tx, offer: i64) -> Res<Vec<i64>> {
    let mine = field("state")
        .eq(GATHERED)
        .and(field("batch").eq(batch(offer)));
    tx.search(MODEL, every(mine))
}

/// Also those that no list shows.
pub(super) fn every(wanted: Domain) -> Domain {
    let any = field("active").eq(true).or(field("active").eq(false));
    wanted.and(any)
}

fn batch(offer: i64) -> String {
    format!("offer {offer}")
}

fn take_file(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let offer = one(ids)?;
    let plan = plan(tx, offer)?;
    let step = usize::try_from(args.int(STEP)?).unwrap_or(usize::MAX);
    let Some(entry) = plan.entries.get(step) else {
        return refuse(CHANGED);
    };
    let text = args.text(TEXT);
    let package = check_file(&text, entry)?;
    let mut vals = told(&package, &text);
    vals.put("state", GATHERED);
    vals.put("active", false);
    vals.put("store", plan.repo.as_str());
    vals.put("batch", batch(offer));
    tx.create(MODEL, vals)?;
    let next = step.saturating_add(1);
    if next < plan.entries.len() {
        return ask_file(&plan, next);
    }
    finish(tx, offer, &plan)
}

const CHANGED: &str = "받는 동안 목록이나 모듈이 바뀌었습니다. 처음부터 다시 받으십시오.";

fn check_file(text: &str, entry: &Entry) -> Res<Package> {
    let sum = to_hex(&sha256(text.as_bytes()));
    if i64::try_from(text.len()) != Ok(entry.size) || sum != entry.sha256 {
        return refuse(&format!(
            "{} {}: 받은 파일이 목록에 적힌 것과 다릅니다. 방금 올린 것이면 몇 분 뒤에 다시 하십시오.",
            entry.title, entry.version
        ));
    }
    let package = package(text)?;
    if !entry.agrees(&Entry::of(&package, text, entry.file.clone())) {
        return refuse(&format!(
            "{} {}: 목록이 이 파일을 다르게 말합니다. 스토어를 맡은 사람에게 알리십시오.",
            entry.title, entry.version
        ));
    }
    Ok(package)
}

/// All are there. They are tried together, since the one can't do without the others.
fn finish(tx: &mut Tx, offer: i64, plan: &Plan) -> Res<Outcome> {
    let ids = gathered(tx, offer)?;
    let mut files: Vec<(String, bool)> = Vec::new();
    for planned in planned(tx)? {
        files.push((planned.text, planned.is_off));
    }
    let mut members = Vec::new();
    for entry in &plan.entries {
        let mut found = None;
        for id in &ids {
            if tx.text(MODEL, *id, "sha256")? == entry.sha256 {
                found = Some(*id);
            }
        }
        let Some(id) = found else {
            return refuse(CHANGED);
        };
        files.push((tx.text(MODEL, id, "text")?, false));
        members.push((id, entry));
    }
    if ids.len() != members.len() {
        return refuse(CHANGED);
    }
    tx.registry().would_fit(&files)?;
    for (id, entry) in &members {
        if let Some(known) = update::current(tx, &entry.name)? {
            if tx.text(MODEL, known, "state")? != WAITING
                || !tx.text(MODEL, known, "wish")?.is_empty()
            {
                return refuse(&format!("{}: 이미 있는 모듈입니다.", entry.title));
            }
            for old in together(tx, known)? {
                put_away(tx, old, "스토어에서 받은 파일이 대신합니다.")?;
            }
        }
        let mut others = Vec::new();
        for (_, other) in members.iter().filter(|(other, _)| other != id) {
            let rights = other.asks.lines();
            let rights = if rights.is_empty() {
                "  필요한 권한이 없습니다.".to_string()
            } else {
                format!("  {}", rights.join("\n  "))
            };
            others.push(format!(
                "{} {} {}\n{rights}",
                other.title,
                other.full_name(),
                other.version
            ));
        }
        // By a number that no other try has, so that what is left of an old one never joins in.
        let (first, _) = members
            .first()
            .ok_or_else(|| Error::Bug("no files".to_string()))?;
        let vals = vals! {
            "state" => WAITING,
            "active" => true,
            "batch" => if members.len() > 1 { format!("module {first}") } else { String::new() },
            "others" => others.join("\n\n"),
        };
        tx.write(MODEL, &[*id], vals)?;
        let words = format!(
            "스토어 {}에서 받았습니다. SHA-256: {}",
            plan.repo, entry.sha256
        );
        tx.post(MODEL, *id, &words)?;
    }
    let (first, _) = members
        .first()
        .ok_or_else(|| Error::Bug("no files".to_string()))?;
    Ok(Outcome::open(MODEL, *first))
}

/// Those that came with this one and are in the same state. It is among them.
pub(super) fn together(tx: &mut Tx, id: i64) -> Res<Vec<i64>> {
    let batch = tx.text(MODEL, id, "batch")?;
    if batch.is_empty() {
        return Ok(vec![id]);
    }
    let wish = tx.text(MODEL, id, "wish")?;
    let same = field("batch")
        .eq(batch)
        .and(field("state").eq(tx.text(MODEL, id, "state")?));
    let mut found = Vec::new();
    for other in tx.search(MODEL, same)? {
        if tx.text(MODEL, other, "wish")? == wish {
            found.push(other);
        }
    }
    Ok(found)
}

fn refuse<T>(text: &str) -> Res<T> {
    Err(Error::Invalid(text.to_string()))
}

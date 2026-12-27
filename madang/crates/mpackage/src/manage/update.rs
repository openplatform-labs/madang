//! A new version of a module that is there. It has a record of its own until it takes the place of the old one, and all that
//! wait are tried and exchanged together, since one may need the other.
//!
//! The try opens a copy of the ledger with the new files. It takes as long as a start does, so it runs beside the work, and
//! the page shows what has come of it later.

use super::acts::{package, put_away, told};
use super::*;
use crate::compare::{Differences, compare};
use crate::declare::Base;
use crate::read::{Package, is_newer};
use crate::store::{IN_USE, STOPPED, declare_files};
use mbase::crypto::{sha256, to_hex};
use mbase::platform::log;
use mbase::{Clock, Error, Json, Res};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

/// Set while somebody waits for a try.
const TRY: &str = "modules.try";
/// Where the copy is that is tried. Nothing in it is ever used.
const TRIAL: &str = "modules.trial";
pub(super) const ASKED: &str = "asked";
pub(super) const PASSED: &str = "passed";
const REFUSED: &str = "refused";
pub(super) const TESTS: [(&str, &str); 3] = [
    (ASKED, "확인하는 중"),
    (PASSED, "바꿀 수 있음"),
    (REFUSED, "바꿀 수 없음"),
];
const NOTHING: &str = "없습니다.";
const BY_HAND: &str = "직접 고칠 것: ";
const NO_WAY_BACK: &str =
    "바꾼 뒤에는 모듈만 옛 버전으로 되돌릴 수 없습니다. 바꾸는 순간 새 필드에 값이 들어갑니다";

fn refuse<T>(text: &str) -> Res<T> {
    Err(Error::Invalid(text.to_string()))
}

/// The record of the module itself, not that of a new version.
pub(super) fn current(tx: &mut Tx, name: &str) -> Res<Option<i64>> {
    tx.find(MODEL, field("name").eq(name).and(field("state").ne(UPDATE)))
}

fn updates(tx: &mut Tx) -> Res<Vec<i64>> {
    tx.search(MODEL, field("state").eq(UPDATE))
}

/// A file of the next start in place of the present one.
pub(super) struct New {
    pub name: String,
    pub text: String,
}

/// Those that are allowed, or all that wait.
pub(super) fn new_versions(tx: &mut Tx, with_all: bool) -> Res<Vec<New>> {
    let mut found = Vec::new();
    for id in updates(tx)? {
        if with_all || tx.text(MODEL, id, "wish")? == EXCHANGE {
            found.push(New {
                name: tx.text(MODEL, id, "name")?,
                text: tx.text(MODEL, id, "text")?,
            });
        }
    }
    Ok(found)
}

/// Keeps a file that has just come in as the new version of `known`.
pub(super) fn take(tx: &mut Tx, id: i64, known: i64, new: &Package, text: &str) -> Res<()> {
    let head = &new.head;
    if !tx.text(MODEL, known, "wish")?.is_empty() {
        return refuse(&format!(
            "{}: 다시 시작하면 적용할 일이 있습니다. 먼저 적용하거나 '하지 않기'를 누르십시오.",
            head.name
        ));
    }
    let old = package(&tx.text(MODEL, known, "text")?)?;
    must_be_newer(tx, known, new, &old, text)?;
    let same = field("name")
        .eq(head.name.as_str())
        .and(field("state").eq(UPDATE));
    for before in tx.search(MODEL, same)? {
        if !tx.text(MODEL, before, "wish")?.is_empty() {
            return refuse(&format!(
                "{}: 이미 허락한 새 버전이 있습니다. 거기에서 먼저 '하지 않기'를 누르십시오.",
                head.name
            ));
        }
        put_away(tx, before, "새로 올린 파일이 대신합니다.")?;
    }
    let mut vals = told(new, text);
    vals.put("state", UPDATE);
    vals.put("was", old.head.version.as_str());
    tx.write(MODEL, &[id], vals)?;
    ask(tx)
}

fn must_be_newer(tx: &mut Tx, known: i64, new: &Package, old: &Package, text: &str) -> Res<()> {
    let (is, was) = (&new.head, &old.head);
    let name = &is.name;
    if tx.text(MODEL, known, "sha256")? == to_hex(&sha256(text.as_bytes())) {
        return refuse(&format!("{name}: 이미 쓰는 파일입니다."));
    }
    if is.maker != was.maker {
        return refuse(&format!(
            "{name}: 제작자가 다릅니다. 쓰는 것은 {}, 올린 것은 {}의 모듈입니다.",
            was.maker, is.maker
        ));
    }
    if is.version == was.version {
        return refuse(&format!(
            "{name}: 버전은 {}(으)로 같은데 내용이 다릅니다. 버전을 올린 파일이어야 합니다.",
            is.version
        ));
    }
    if !is_newer(&is.version, &was.version) {
        return refuse(&format!(
            "{name}: 쓰는 버전 {}보다 낮은 {}입니다.",
            was.version, is.version
        ));
    }
    Ok(())
}

/// What was seen of an earlier try doesn't hold any more.
fn ask(tx: &mut Tx) -> Res<()> {
    let ids = updates(tx)?;
    let mut vals = vals! { "test" => ASKED, "trouble" => "" };
    for name in ["gains", "terms", "losses", "rules", "effects", "by_hand"] {
        vals.put(name, "");
    }
    tx.write(MODEL, &ids, vals)?;
    tx.set_setting(TRY, "1")
}

pub(super) fn test(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    super::acts::one(ids)?;
    if tx.count(MODEL, field("state").eq(UPDATE).and(field("wish").is_set()))? > 0 {
        return refuse("허락한 새 버전이 있습니다. 거기에서 먼저 '하지 않기'를 누르십시오.");
    }
    ask(tx)?;
    Ok(Outcome::Done)
}

/// The page doesn't change by itself.
pub(super) fn look(_: &mut Tx, _: &[i64], _: &Vals) -> Res<Outcome> {
    Ok(Outcome::Done)
}

/// All that wait are allowed together, as they were tried together.
pub(super) fn exchange(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let id = super::acts::one(ids)?;
    if tx.text(MODEL, id, "seen")? != plan(tx, true)? {
        ask(tx)?;
        return Ok(Outcome::Notice(
            "확인한 뒤에 모듈의 구성이 바뀌었습니다. 다시 확인하고 있으니 결과를 보고 허락하십시오.".to_string(),
        ));
    }
    let (by, now) = (tx.uid(), tx.now());
    for id in updates(tx)? {
        if tx.text(MODEL, id, "test")? != PASSED {
            return refuse("확인이 끝나지 않았거나 바꿀 수 없는 새 버전이 있습니다.");
        }
        let vals = vals! {
            "allowed_by" => by, "allowed_at" => now, "wish" => EXCHANGE, "trouble" => ""
        };
        tx.write(MODEL, &[id], vals)?;
        tx.post(MODEL, id, "새 버전으로 바꾸는 것을 허락했습니다.")?;
    }
    try_out(tx)?;
    Ok(Outcome::Notice(
        "적어 두었습니다. 마당을 다시 시작하면 바꿉니다. 그 전에 백업합니다.".to_string(),
    ))
}

/// Takes the permission from all of them, as they had it together.
pub(super) fn keep_old(tx: &mut Tx) -> Res<()> {
    for id in updates(tx)? {
        let vals = vals! {
            "wish" => Value::Null, "allowed_by" => Value::Null, "allowed_at" => Value::Null
        };
        tx.write(MODEL, &[id], vals)?;
    }
    Ok(())
}

/// Says which files the next start would have, and which it would replace. The same only as long as nothing changes.
pub(super) fn plan(tx: &mut Tx, with_all: bool) -> Res<String> {
    let mut lines = Vec::new();
    for one in planned_with(tx, with_all)? {
        let sum = to_hex(&sha256(one.text.as_bytes()));
        let was = tx.text(MODEL, one.id, "sha256")?;
        lines.push(format!("{} {was} {sum} {}", one.name, one.is_off));
    }
    lines.sort();
    Ok(to_hex(&sha256(lines.join("\n").as_bytes())))
}

/// Whether the administrator is waiting for a try.
pub fn wants_trial(app: &App) -> Res<bool> {
    app.run(&Ctx::system(), |tx| {
        Ok(tx.setting(TRY)?.is_some_and(|text| !text.is_empty()))
    })
}

/// What is to be tried.
struct Job {
    plan: String,
    /// Each file with whether it is stopped, as it is now and as it would be.
    now: Vec<(String, bool)>,
    then: Vec<(String, bool)>,
    /// The record of each new version, with the old file and the new one.
    pairs: Vec<(i64, String, String)>,
}

fn job(tx: &mut Tx) -> Res<Job> {
    tx.set_setting(TRY, "")?;
    let mut pairs = Vec::new();
    for id in updates(tx)? {
        let name = tx.text(MODEL, id, "name")?;
        if let Some(known) = current(tx, &name)? {
            let old = tx.text(MODEL, known, "text")?;
            pairs.push((id, old, tx.text(MODEL, id, "text")?));
        }
    }
    let mut now = Vec::new();
    for id in tx.search(MODEL, field("state").is_in(keys(&[IN_USE, STOPPED])))? {
        let is_off = tx.text(MODEL, id, "state")? == STOPPED;
        now.push((tx.text(MODEL, id, "text")?, is_off));
    }
    let then = planned_with(tx, true)?.into_iter();
    Ok(Job {
        plan: plan(tx, true)?,
        now,
        then: then.map(|one| (one.text, one.is_off)).collect(),
        pairs,
    })
}

/// Tries the new versions on a copy and writes down what has come of it. The work goes on meanwhile.
pub fn try_new_versions(app: &App, base: &Base<'_>, folder: &Path) -> Res<()> {
    let job = app.run(&Ctx::system(), job)?;
    if job.pairs.is_empty() {
        return Ok(());
    }
    log("info", "trying new versions of modules on a copy");
    let trial = folder.join(TRIAL);
    forget_trial(folder)?;
    let result = on_copy(app, base, &job, trial.as_path());
    let cleaned = forget_trial(folder);
    let result = result.and_then(|seen| cleaned.map(|()| seen));
    app.run(&Ctx::system(), |tx| {
        // The administrator may have changed his mind meanwhile.
        if plan(tx, true)? != job.plan {
            return if updates(tx)?.is_empty() {
                Ok(())
            } else {
                ask(tx)
            };
        }
        for (id, _, _) in &job.pairs {
            let vals = match &result {
                Ok(seen) => {
                    let mut vals = seen.pages.get(id).cloned().unwrap_or_default();
                    vals.put("test", PASSED);
                    vals.put("seen", job.plan.as_str());
                    vals.put("counts", seen.counts.as_str());
                    vals
                }
                Err(error) => vals! { "test" => REFUSED, "trouble" => error.user_message() },
            };
            tx.write(MODEL, &[*id], vals)?;
        }
        Ok(())
    })
}

/// What an earlier program may have left of a try.
pub fn forget_trial(folder: &Path) -> Res<()> {
    let trial = folder.join(TRIAL);
    if trial.as_path().exists() {
        fs::remove_dir_all(trial.as_path())?;
    }
    Ok(())
}

struct Seen {
    /// For the record of each new version.
    pages: BTreeMap<i64, Vals>,
    counts: String,
}

fn on_copy(app: &App, base: &Base<'_>, job: &Job, trial: &Path) -> Res<Seen> {
    let twin = app.twin(trial)?;
    twin.write()?;
    let registry = declare_files(base, &job.then, "")?;
    let mut db = Db::open(trial, registry, Clock::system())?;
    let notes: Vec<Note> = db.news().to_vec();
    let mut differences = Vec::new();
    for (id, old, new) in &job.pairs {
        let (was, is) = (package(old)?, package(new)?);
        differences.push((*id, compare((&was, old), (&is, new))));
    }
    let mut members = BTreeMap::new();
    db.run(&Ctx::system(), |tx| {
        for gain in differences.iter().flat_map(|(_, it)| it.gains.iter()) {
            if !gain.group.is_empty() {
                let count = count_members(tx, &gain.group)?;
                members.insert(gain.group.clone(), count);
            }
        }
        Ok(())
    })?;
    drop(db);
    let before = if notes.iter().any(|note| note.key.starts_with("guard ")) {
        fs::remove_dir_all(trial)?;
        twin.write()?;
        let registry = declare_files(base, &job.now, "again ")?;
        counts(Db::open(trial, registry, Clock::system())?.news())
    } else {
        BTreeMap::new()
    };
    let mut pages = BTreeMap::new();
    for (id, found) in &differences {
        pages.insert(*id, page(found, &notes, &before, &members));
    }
    let counts = counts(&notes).into_iter();
    let counts = counts.map(|(key, count)| {
        let count = i64::try_from(count).unwrap_or(i64::MAX);
        Json::obj(vec![
            ("what", Json::from(key.as_str())),
            ("count", Json::from(count)),
        ])
    });
    Ok(Seen {
        pages,
        counts: Json::Arr(counts.collect()).to_string(),
    })
}

fn counts(notes: &[Note]) -> BTreeMap<String, usize> {
    let counted = notes.iter().filter(|note| !note.key.is_empty());
    counted.map(|note| (note.key.clone(), note.count)).collect()
}

/// Everybody who has the group, also by another one.
fn count_members(tx: &mut Tx, code: &str) -> Res<usize> {
    let mut groups: BTreeSet<i64> = BTreeSet::new();
    let mut next = tx.search("res.groups", field("code").eq(code))?;
    while !next.is_empty() {
        groups.extend(next.iter().copied());
        let more = tx.search("res.groups", field("implied_ids").is_in(next))?;
        next = more.into_iter().filter(|id| !groups.contains(id)).collect();
    }
    let groups: Vec<i64> = groups.into_iter().collect();
    tx.count("res.users", field("group_ids").is_in(groups))
}

/// What the page says. The records are those of all new versions together, so that each page has all of it.
fn page(
    found: &Differences,
    notes: &[Note],
    before: &BTreeMap<String, usize>,
    members: &BTreeMap<String, usize>,
) -> Vals {
    let mut gains = Vec::new();
    for gain in &found.gains {
        let people = members.get(&gain.group);
        let people = people.map_or(String::new(), |count| format!(" · 지금 {count}명이 얻음"));
        gains.push(format!("{}{people}", gain.text));
    }
    let (mut effects, mut by_hand) = (Vec::new(), found.by_hand.clone());
    for note in notes {
        let text = note.to_string();
        if text.starts_with(BY_HAND) {
            by_hand.push(text);
            continue;
        }
        let known = before.get(&note.key).copied().unwrap_or(0);
        if note.count > 0 && note.count <= known {
            continue;
        }
        effects.push(if known > 0 {
            format!("{text} 그 가운데 {known}건은 지금 버전에서도 맞지 않습니다.")
        } else {
            text
        });
    }
    effects.extend(found.labels.iter().cloned());
    if !found.filled.is_empty() {
        effects.push(format!("{NO_WAY_BACK}: {}.", found.filled.join(", ")));
    }
    let list = |lines: &[String]| {
        if lines.is_empty() {
            NOTHING.to_string()
        } else {
            lines.join("\n")
        }
    };
    let by_hand: Vec<String> = by_hand
        .iter()
        .map(|text| text.strip_prefix(BY_HAND).unwrap_or(text).to_string())
        .collect();
    vals! {
        "gains" => if gains.is_empty() { "늘어난 권한이 없습니다.".to_string() } else { gains.join("\n") },
        "terms" => list(&found.terms),
        "losses" => list(&found.losses),
        "rules" => list(&found.rules),
        "effects" => list(&effects),
        "by_hand" => list(&by_hand),
        "trouble" => "",
    }
}

/// Refuses a start in which more records change than the administrator has seen. Call it before anybody works.
pub fn agree(app: &App, notes: &[Note]) -> Res<()> {
    app.run(&Ctx::system(), |tx| {
        let wished = field("state").eq(UPDATE).and(field("wish").eq(EXCHANGE));
        let Some(id) = tx.find(MODEL, wished)? else {
            return Ok(());
        };
        let mut seen: BTreeMap<String, i64> = BTreeMap::new();
        for one in Json::parse(&tx.text(MODEL, id, "counts")?)?
            .as_arr()
            .unwrap_or_default()
        {
            seen.insert(one.str("what")?.to_string(), one.int("count")?);
        }
        for note in notes.iter().filter(|note| !note.key.is_empty()) {
            let known = seen.get(&note.key).copied().unwrap_or(0);
            if i64::try_from(note.count).unwrap_or(i64::MAX) > known {
                return refuse(&format!(
                    "확인한 뒤에 들어온 문서가 있어 달라지는 것이 늘었습니다({known}건에서 {}건으로). 다시 확인하고 허락하십시오.\n{}",
                    note.count, note.text
                ));
            }
        }
        Ok(())
    })
}

/// Closes the records of new versions that are in use now, or that have lost their module. `failed` is of the last start.
pub(super) fn close(tx: &mut Tx) -> Res<()> {
    for id in updates(tx)? {
        let name = tx.text(MODEL, id, "name")?;
        let known = current(tx, &name)?;
        let is_there = match known {
            Some(known) => [IN_USE, STOPPED].contains(&tx.text(MODEL, known, "state")?.as_str()),
            None => false,
        };
        let Some(known) = known.filter(|_| is_there) else {
            put_away(tx, id, "이 모듈이 없어져 치웠습니다.")?;
            continue;
        };
        if tx.text(MODEL, known, "sha256")? != tx.text(MODEL, id, "sha256")? {
            // The try was cut off with the last program.
            if tx.text(MODEL, id, "test")? == ASKED {
                tx.set_setting(TRY, "1")?;
            }
            continue;
        }
        let was = tx.text(MODEL, id, "was")?;
        let version = tx.text(MODEL, id, "version")?;
        let mut words = format!("새 버전으로 바꿨습니다: {was} → {version}");
        for (title, name) in [
            ("늘어난 권한", "gains"),
            ("바뀐 조건", "terms"),
            ("지키기, 버튼, 반응", "rules"),
            ("달라진 자료", "effects"),
            ("직접 고칠 것", "by_hand"),
        ] {
            let text = tx.text(MODEL, id, name)?;
            if !text.is_empty() && text != NOTHING {
                words.push_str(&format!("\n\n{title}\n{text}"));
            }
        }
        if let Some(by) = tx.link(MODEL, id, "allowed_by")? {
            let at = tx.get(MODEL, id, "allowed_at")?;
            let vals = vals! { "allowed_by" => by, "allowed_at" => at, "trouble" => "" };
            tx.write(MODEL, &[known], vals)?;
        }
        tx.post(MODEL, known, &words)?;
        put_away(tx, id, "이 버전을 쓰기 시작했습니다.")?;
    }
    Ok(())
}

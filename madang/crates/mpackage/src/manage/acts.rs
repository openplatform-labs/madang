//! What the administrator does with a module. Everything is checked at once and carried out with the next start.

use super::left::left;
use super::*;
use crate::bundle;
use crate::declare::REACTS;
use crate::fault::{Faults, lines};
use crate::read::{Package, read};
use crate::store::{IN_USE, STOPPED, permissions};
use mbase::crypto::{sha256, to_hex};
use mbase::{Dec, Error, Res};

pub(super) fn register(b: &mut Builder) -> Res<()> {
    let is_calm = || field("wish").is_empty();
    let is = |state: &str| field("state").eq(state).and(is_calm());
    let is_there = field("state")
        .is_in(keys(&[IN_USE, STOPPED]))
        .and(is_calm());
    b.extend(MODEL)
        .on_create(take)
        .action(
            of_admin(Action::new("install", "허락하고 설치", install))
                .visible_when(is(WAITING))
                .ask("이 모듈을 허락할까요? 누가 만들었는지 마당이 확인하지 못했고, 화면에 적힌 권한으로 재고와 장부를 바꿀 수 있습니다."),
        )
        .action(of_admin(Action::new("start", "다시 켜기", start)).visible_when(is(STOPPED)))
        .action(
            of_admin(Action::new("stop", "중지", stop))
                .visible_when(is(IN_USE))
                .ask("이 모듈을 중지할까요? 메뉴와 버튼이 없어지고 새 문서를 만들 수 없습니다. 있던 문서는 읽을 수 있습니다."),
        )
        .action(
            of_admin(Action::new("remove", "지우기", remove))
                .visible_when(is_there)
                .ask("이 모듈을 지울까요? 남은 자료가 없을 때만 됩니다. 지우기 전에 백업합니다."),
        )
        .action(of_admin(Action::new("drop", "올린 파일 치우기", drop_file)).visible_when(is(WAITING)))
        .action(
            of_admin(Action::new("restart", "지금 다시 시작", restart))
                .visible_when(field("wish").is_set())
                .ask("마당을 지금 다시 시작할까요? 모두 로그아웃되고, 저장하지 않고 쓰던 글은 사라집니다."),
        )
        .action(of_admin(Action::new("keep", "하지 않기", keep)).visible_when(field("wish").is_set()))
        .done()
}

fn of_admin(action: Action) -> Action {
    action.groups(&[ADMINS]).read_only().sudo()
}

fn refuse(text: &str) -> Error {
    Error::Invalid(text.to_string())
}

fn one(ids: &[i64]) -> Res<i64> {
    match ids {
        [id] => Ok(*id),
        _ => Err(refuse("한 번에 한 모듈씩 처리하십시오.")),
    }
}

/// Reads the file of a new record. One that wouldn't work doesn't get in.
fn take(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        // The program itself knows what it writes.
        if tx.text(MODEL, *id, "state")? != NEW {
            continue;
        }
        let text = tx.text(MODEL, *id, "text")?;
        if text.is_empty() {
            return Err(refuse("모듈 파일을 고르십시오."));
        }
        let package = package(&text)?;
        let name = package.head.name.as_str();
        let same = field("name").eq(name).and(field("id").ne(*id));
        if let Some(known) = tx.find(MODEL, same)? {
            let is_waiting = tx.text(MODEL, known, "state")? == WAITING
                && tx.text(MODEL, known, "wish")?.is_empty();
            if !is_waiting {
                return Err(refuse(&format!(
                    "{name}: 이미 있는 모듈입니다. 새 버전으로 바꾸는 일은 아직 이 화면에서 하지 못합니다."
                )));
            }
            put_away(tx, known, "새로 올린 파일이 대신합니다.")?;
        }
        let mut files: Vec<(String, bool)> = Vec::new();
        for planned in planned(tx)? {
            files.push((planned.text, planned.is_off));
        }
        files.push((text.clone(), false));
        tx.registry().would_fit(&files)?;
        let mut vals = told(&package, &text);
        vals.put("state", WAITING);
        tx.write(MODEL, &[*id], vals)?;
    }
    Ok(())
}

pub(super) fn package(text: &str) -> Res<Package> {
    let mut faults = Faults::default();
    let package = read(text, &mut faults);
    if faults.list.is_empty() {
        return Ok(package);
    }
    Err(Error::Invalid(lines(&faults.list)))
}

/// What the record says about a file.
pub(super) fn told(package: &Package, text: &str) -> Vals {
    let head = &package.head;
    vals! {
        "text" => text,
        "name" => head.name.as_str(),
        "label" => head.label.as_str(),
        "maker" => head.maker.as_str(),
        "version" => head.version.as_str(),
        "summary" => head.summary.as_str(),
        "permissions" => permissions(package).join("\n"),
        "about" => package.about.as_str(),
        "files" => contents(package, text),
        "sha256" => to_hex(&sha256(text.as_bytes())),
    }
}

/// The files of a bundle with their sizes, in the order in which they are read. Empty for a single file.
fn contents(package: &Package, text: &str) -> String {
    if !bundle::is_bundle(text) {
        return String::new();
    }
    let pieces = bundle::open(text).unwrap_or_default();
    let mut lines = Vec::new();
    for path in &package.head.files {
        if let Some(piece) = pieces.iter().find(|piece| piece.path == *path) {
            let size = Dec::from(i32::try_from(piece.text.len()).unwrap_or_default()).grouped(0);
            lines.push(format!("{path} ({size}바이트)"));
        }
    }
    lines.join("\n")
}

/// The record stays, so that the history of it does.
pub(super) fn put_away(tx: &mut Tx, id: i64, why: &str) -> Res<()> {
    let vals = vals! {
        "state" => GONE,
        "active" => false,
        "wish" => Value::Null,
        "trouble" => "",
        "text" => "",
    };
    tx.write(MODEL, &[id], vals)?;
    tx.post(MODEL, id, why)?;
    Ok(())
}

/// Notes the wish, if the program could start with it.
fn wish(tx: &mut Tx, id: i64, wish: &str, words: &str) -> Res<Outcome> {
    tx.write(MODEL, &[id], vals! { "wish" => wish, "trouble" => "" })?;
    try_out(tx)?;
    tx.post(MODEL, id, words)?;
    Ok(Outcome::Notice(
        "적어 두었습니다. 마당을 다시 시작하면 적용됩니다.".to_string(),
    ))
}

fn install(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let id = one(ids)?;
    let (by, now) = (tx.uid(), tx.now());
    let vals = vals! { "allowed_by" => by, "allowed_at" => now };
    tx.write(MODEL, &[id], vals)?;
    let words = format!(
        "설치를 허락했습니다. {}/{} {}\nSHA-256: {}\n{}",
        tx.text(MODEL, id, "maker")?,
        tx.text(MODEL, id, "name")?,
        tx.text(MODEL, id, "version")?,
        tx.text(MODEL, id, "sha256")?,
        tx.text(MODEL, id, "permissions")?
    );
    wish(tx, id, INSTALL, &words)
}

fn start(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let id = one(ids)?;
    let package = of_record(tx, id)?;
    for other in planned(tx)? {
        if other.is_off && needs(&package, &self::package(&other.text)?) {
            return Err(refuse(&format!(
                "이 모듈이 기대는 {}이(가) 중지되어 있습니다. 그것을 먼저 켜십시오.",
                other.name
            )));
        }
    }
    wish(tx, id, START, "다시 켜기로 했습니다.")
}

fn stop(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let id = one(ids)?;
    let package = of_record(tx, id)?;
    if package.reacts() {
        return Err(refuse(REACTS));
    }
    let users = users_of(tx, id, &package, true)?;
    if !users.is_empty() {
        return Err(refuse(&format!(
            "이 모듈에 기대는 모듈이 쓰는 중입니다: {}. 그것을 먼저 중지하십시오.",
            users.join(", ")
        )));
    }
    wish(tx, id, STOP, "중지하기로 했습니다.")
}

fn remove(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let id = one(ids)?;
    let package = of_record(tx, id)?;
    let users = users_of(tx, id, &package, false)?;
    if !users.is_empty() {
        return Err(refuse(&format!(
            "이 모듈에 기대는 모듈이 있습니다: {}. 그것을 먼저 지우십시오.",
            users.join(", ")
        )));
    }
    let left = left(tx, &package)?;
    if !left.is_empty() {
        // A list to work through, so it stays on the page.
        tx.set(MODEL, id, "trouble", kept(&left))?;
        return Ok(Outcome::Notice(
            "남은 자료가 있어 지우지 않았습니다. 무엇이 남았는지 아래에 적었습니다.".to_string(),
        ));
    }
    wish(tx, id, REMOVE, "지우기로 했습니다.")
}

pub(super) fn must_be_empty(tx: &mut Tx, package: &Package) -> Res<()> {
    let left = left(tx, package)?;
    if left.is_empty() {
        return Ok(());
    }
    Err(refuse(&kept(&left)))
}

fn kept(left: &[String]) -> String {
    format!(
        "이 모듈의 자료가 남아 있어 지울 수 없습니다. 중지는 할 수 있습니다.\n{}",
        left.join("\n")
    )
}

fn of_record(tx: &mut Tx, id: i64) -> Res<Package> {
    package(&tx.text(MODEL, id, "text")?)
}

fn needs(user: &Package, used: &Package) -> bool {
    let name = format!("{}/{}", used.head.maker, used.head.name);
    user.head.needs.iter().any(|(needed, _)| *needed == name)
}

/// The names of the modules that build on this one.
fn users_of(tx: &mut Tx, id: i64, package: &Package, only_in_use: bool) -> Res<Vec<String>> {
    let mut found = Vec::new();
    for other in planned(tx)? {
        if other.id != id
            && !(only_in_use && other.is_off)
            && needs(&self::package(&other.text)?, package)
        {
            found.push(other.name);
        }
    }
    Ok(found)
}

fn drop_file(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    put_away(tx, one(ids)?, "허락하지 않고 치웠습니다.")?;
    Ok(Outcome::Notice(
        "치웠습니다. 자료 폴더에 직접 넣은 파일이면 거기에서도 지우십시오.".to_string(),
    ))
}

fn keep(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let id = one(ids)?;
    let mut vals = vals! { "wish" => Value::Null };
    if tx.text(MODEL, id, "wish")? == INSTALL {
        vals.put("allowed_by", Value::Null);
        vals.put("allowed_at", Value::Null);
    }
    tx.write(MODEL, &[id], vals)?;
    // Another wish may have counted on this one.
    try_out(tx)?;
    tx.post(MODEL, id, "하지 않기로 했습니다.")?;
    Ok(Outcome::Done)
}

fn restart(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    tx.set_setting(RESTART, "1")?;
    tx.post(MODEL, one(ids)?, "마당을 다시 시작했습니다.")?;
    Ok(Outcome::Notice(
        "마당을 다시 시작합니다. 잠시 뒤에 다시 로그인하십시오.".to_string(),
    ))
}

//! The modules of the program on a screen of the administration.
//!
//! What counts is in the data folder: the files and their permissions, see `store`. The records here say the same to the
//! administrator, and what he has asked for. The program carries that out when it starts again, since a module is declared
//! before the ledger is opened: `settle` changes the files, and `tell` says what has become of it.

mod acts;
mod left;
mod screens;
mod settle;
mod shop;
mod tell;
mod update;

use mbase::{Error, Res};
use mkernel::*;
use mui::{App, Module};

pub use left::left;
pub use settle::settle;
pub use shop::{OFFER, OFFICIAL, STORE};
pub use tell::{Builtin, tell};
pub use update::{agree, forget_trial, try_new_versions, wants_trial};

pub use crate::backup::{forget as changed, recover};

pub const MODEL: &str = "ir.module";
/// The only group that sees them.
const ADMINS: &str = "base.system";
/// Set from when the administrator has asked for a new start until the program has started.
const RESTART: &str = "modules.restart";
/// The state of a record until its file has been read.
const NEW: &str = "new";
const BUILTIN: &str = "builtin";
const WAITING: &str = "waiting";
const GONE: &str = "gone";
/// Another version of a module that is there.
const UPDATE: &str = "update";
/// Has come from a store while others that belong to it are still on their way.
const GATHERED: &str = "gathered";
const STATES: [(&str, &str); 8] = [
    (NEW, "올리는 중"),
    (WAITING, "허락 필요"),
    (crate::store::IN_USE, "사용 중"),
    (crate::store::STOPPED, "중지"),
    (BUILTIN, "기본 모듈"),
    (GONE, "지움"),
    (UPDATE, "새 버전"),
    (GATHERED, "받는 중"),
];
const INSTALL: &str = "install";
const STOP: &str = "stop";
const START: &str = "start";
const REMOVE: &str = "remove";
const EXCHANGE: &str = "exchange";
const WISHES: [(&str, &str); 5] = [
    (INSTALL, "설치"),
    (STOP, "중지"),
    (START, "다시 켜기"),
    (REMOVE, "지우기"),
    (EXCHANGE, "새 버전으로 바꾸기"),
];

/// Comes last, so that its stage stands below those of the work.
pub const MODULE: Module = Module {
    models,
    screens: mui::no_screens,
    admin: screens::admin,
};

fn models(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "모듈")
        .field("text", multiline("모듈 파일").help(
            "모듈의 파일(.mod나 .madang) 하나를 고르십시오. 저장하면 마당이 읽고 검사합니다. 허락하기 전에는 쓰지 않습니다.",
        ))
        .field("name", text("코드").readonly().indexed())
        .field("label", text("이름").readonly())
        .field("maker", text("제작자").readonly())
        .field("version", text("버전").readonly())
        .field("summary", text("하는 일").readonly())
        .field("permissions", multiline("권한").readonly())
        .field("about", multiline("소개").readonly())
        .field("files", multiline("들어 있는 파일").readonly())
        .field("sha256", text("파일의 SHA-256").readonly())
        // Where it came from. Empty for a file that somebody has put there or uploaded.
        .field("store", text("받은 스토어").readonly())
        // What has come together is allowed together.
        .field("batch", text("함께 받은 묶음").readonly())
        .field("others", multiline("함께 설치하는 모듈").readonly())
        .field("state", choice("상태", &STATES).readonly().default(NEW))
        .field("wish", choice("다시 시작하면", &WISHES).readonly())
        .field("trouble", multiline("하지 못한 까닭").readonly())
        .field("allowed_by", many2one("허락한 사람", "res.users").readonly())
        .field("allowed_at", datetime("허락한 때").readonly())
        .field("was", text("지금 버전").readonly())
        .field("test", choice("확인", &update::TESTS).readonly())
        .field("gains", multiline("늘어난 권한").readonly())
        .field("terms", multiline("바뀐 조건").readonly())
        .field("losses", multiline("줄어든 권한").readonly())
        .field("rules", multiline("달라진 규칙과 필드").readonly())
        .field("effects", multiline("달라지는 자료").readonly())
        .field("by_hand", multiline("직접 고칠 것").readonly())
        // What the try was of, and how many records it has counted.
        .field("seen", text("확인한 구성").readonly())
        .field("counts", multiline("확인한 건수").readonly())
        .field("active", boolean("사용").readonly().default(true))
        .title("label")
        .order("label")
        .search_by(&["label", "name", "maker"])
        .logged()
        .permit(ADMINS, "cr", Domain::All)
        .done()?;
    acts::register(b)?;
    shop::models(b)
}

/// Whether the administrator has asked for a new start.
pub fn wants_restart(app: &App) -> Res<bool> {
    app.run(&Ctx::system(), |tx| {
        Ok(tx.setting(RESTART)?.is_some_and(|text| !text.is_empty()))
    })
}

fn keys(states: &[&str]) -> Vec<String> {
    states.iter().map(|state| state.to_string()).collect()
}

/// A module that is in use or stopped, or will be with the next start.
struct Planned {
    id: i64,
    name: String,
    text: String,
    is_off: bool,
}

/// The files of the next start, as far as it is known now.
fn planned(tx: &mut Tx) -> Res<Vec<Planned>> {
    planned_with(tx, false)
}

/// The same, also with the new versions that nobody has allowed yet. The records are those of the modules themselves.
fn planned_with(tx: &mut Tx, with_all: bool) -> Res<Vec<Planned>> {
    let is_file = field("state").is_in(keys(&[crate::store::IN_USE, crate::store::STOPPED]));
    let mut found = Vec::new();
    let is_module = field("state").ne(UPDATE);
    for id in tx.search(MODEL, is_file.or(field("wish").is_set()).and(is_module))? {
        let wish = tx.text(MODEL, id, "wish")?;
        if wish == REMOVE {
            continue;
        }
        let is_off = match wish.as_str() {
            STOP => true,
            START | INSTALL => false,
            _ => tx.text(MODEL, id, "state")? == crate::store::STOPPED,
        };
        found.push(Planned {
            id,
            name: tx.text(MODEL, id, "name")?,
            text: tx.text(MODEL, id, "text")?,
            is_off,
        });
    }
    for new in update::new_versions(tx, with_all)? {
        if let Some(one) = found.iter_mut().find(|one| one.name == new.name) {
            one.text = new.text;
        }
    }
    Ok(found)
}

/// Refuses the next start as it is planned if it couldn't succeed.
fn try_out(tx: &mut Tx) -> Res<()> {
    let planned = planned(tx)?;
    let mut off = Vec::new();
    for one in planned.iter().filter(|it| it.is_off) {
        off.push(acts::package(&one.text)?);
    }
    for one in planned.iter().filter(|it| !it.is_off) {
        let package = acts::package(&one.text)?;
        if let Some(other) = off.iter().find(|other| package.needs(other)) {
            let text = format!("{}: {}", one.name, crate::store::rests(&other.head.name));
            return Err(Error::Invalid(text));
        }
    }
    let files: Vec<(String, bool)> = planned.into_iter().map(|it| (it.text, it.is_off)).collect();
    tx.registry().would_fit(&files)
}

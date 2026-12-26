//! What comes from the directory is changed there. A change here would be gone after the next synchronization, and whoever
//! made it would not know. So each link holds the values that were last written, and nothing else may stand in their place.

use super::PERSON;
use super::plan::{TEXTS, Texts};
use crate::{employee, refuse};
use mbase::{Json, Res};
use mkernel::*;

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.extend(employee::MODEL)
        .field("link_ids", one2many("AD의 사람", PERSON, "employee_id"))
        .field(
            "is_linked",
            boolean("AD에서 옴")
                .compute(is_linked, &["link_ids"])
                .stored(),
        )
        .constraint(
            &[
                "name",
                "code",
                "title",
                "email",
                "phone",
                "department_id.name",
                "manager_id",
                "state",
                "link_ids.seal",
            ],
            check,
        )
        .before("leave", refuse_linked)
        .before("come_back", refuse_linked)
        .done()
}

fn is_linked(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_linked = !tx.links(employee::MODEL, *id, "link_ids")?.is_empty();
        tx.assign(employee::MODEL, *id, "is_linked", is_linked)?;
    }
    Ok(())
}

fn refuse_linked(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.flag(employee::MODEL, *id, "is_linked")? {
            return Err(refuse(
                "이 사원의 재직은 AD에서 옵니다. AD에서 바꾸면 다음 동기화가 옮깁니다. 급하면 시스템 관리자가 사용자 화면에서 계정을 먼저 막으십시오.",
            ));
        }
    }
    Ok(())
}

pub(super) fn write(seal: &Texts) -> String {
    let values = seal.iter().map(|(name, value)| {
        let value = Json::Str(value.clone());
        (name.clone(), value)
    });
    Json::Obj(values.collect()).to_string()
}

pub(super) fn read(text: &str) -> Res<Texts> {
    let mut seal = Texts::new();
    if text.is_empty() {
        return Ok(seal);
    }
    let json = Json::parse(text)?;
    for (name, value) in json.as_obj().unwrap_or(&[]) {
        let value = value.as_str().unwrap_or("").to_string();
        seal.insert(name.clone(), value);
    }
    Ok(seal)
}

fn check(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        for link in tx.links(employee::MODEL, *id, "link_ids")? {
            let seal = read(&tx.text(PERSON, link, "seal")?)?;
            for (name, value) in &seal {
                if value_of(tx, *id, name)? != *value {
                    return Err(refuse(&format!(
                        "'{}'은(는) AD에서 온 값입니다. AD에서 고치면 다음 동기화가 옮깁니다.",
                        label(name)
                    )));
                }
            }
        }
    }
    Ok(())
}

fn value_of(tx: &mut Tx, id: i64, name: &str) -> Res<String> {
    match name {
        "department" => {
            if tx.link(employee::MODEL, id, "department_id")?.is_none() {
                return Ok(String::new());
            }
            tx.text(employee::MODEL, id, "department_id.name")
        }
        "boss" => {
            let boss = tx.link(employee::MODEL, id, "manager_id")?;
            Ok(boss.map(|boss| boss.to_string()).unwrap_or_default())
        }
        "state" => tx.text(employee::MODEL, id, "state"),
        _ if TEXTS.iter().any(|(text, _)| *text == name) => tx.text(employee::MODEL, id, name),
        // Of a version that knew more.
        _ => Ok(String::new()),
    }
}

fn label(name: &str) -> &'static str {
    match name {
        "department" => "부서",
        "boss" => "상사",
        "state" => "상태",
        _ => {
            let mut texts = TEXTS.iter();
            let found = texts.find(|(text, _)| *text == name);
            found.map_or("값", |(_, label)| *label)
        }
    }
}

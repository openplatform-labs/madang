//! Users, their passwords, and the groups that say what they may do.

mod admin;
mod group;
mod password;
mod screens;
mod seed;

pub use admin::members;
pub use group::explain_groups;
pub use seed::{add_groups, give_admin};

use crate::{USER, refuse};
use mbase::{Error, Res};
use mkernel::*;
use mui::Screens;

pub const MODEL: &str = "res.users";
/// Does what no person does, and can't log in.
pub const SYSTEM_LOGIN: &str = "__system__";

/// The accounts that our people log in with: neither the program's own, nor those of connections to the outside or of
/// customers.
pub fn people() -> Domain {
    field("login")
        .ne(SYSTEM_LOGIN)
        .and(field("connection_ids").is_empty())
        .and(field("is_outsider").eq(false))
}

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .change("group_ids", |groups| groups.default_with(usual_group))
        .change("name", |name| name.tracked())
        .change("login", |login| login.tracked())
        .change("active", |active| active.tracked())
        .field("email", text("이메일"))
        .field("phone", text("전화"))
        .constraint(&["login"], check_login)
        .constraint(&["active", "company_id.active"], check_company)
        .on_change(&["active"], keep_self)
        .logged()
        .done()?;
    password::register(b)?;
    admin::register(b)?;
    group::register(b)?;
    b.seed(seed::seed);
    Ok(())
}

pub(crate) fn screens(s: &mut Screens) {
    screens::screens(s);
}

pub(crate) fn admin(s: &mut Screens) {
    screens::admin(s);
    group::admin(s);
}

/// Without any group a user sees nothing at all.
fn usual_group(tx: &mut Tx) -> Res<Value> {
    let groups = tx.sudo(|tx| tx.search("res.groups", field("code").eq(USER)))?;
    Ok(Value::Refs(groups))
}

fn check_login(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let login = tx.text(MODEL, *id, "login")?;
        if login.is_empty() || login.contains(char::is_whitespace) {
            return Err(refuse("'로그인'에는 빈칸을 쓸 수 없습니다."));
        }
    }
    Ok(())
}

fn check_company(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.flag(MODEL, *id, "active")? && !tx.flag(MODEL, *id, "company_id.active")? {
            let name = tx.text(MODEL, *id, "name")?;
            return Err(Error::Invalid(format!(
                "{name} 님의 기본 회사는 사용 중이어야 합니다."
            )));
        }
    }
    Ok(())
}

fn keep_self(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let me = tx.uid();
    if ids.contains(&me) && !tx.flag(MODEL, me, "active")? {
        return Err(refuse("자기 계정은 보관할 수 없습니다."));
    }
    Ok(())
}

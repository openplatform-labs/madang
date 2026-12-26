//! The account of an employee. Only an administrator gives one, since it opens the program: who looks after the people
//! must not get at the rights of somebody else by it.

use super::{MODEL, leave, only_one, working};
use crate::refuse;
use app_base::{SYSTEM, user};
use mbase::{Error, Res};
use mkernel::*;

pub(super) fn register(b: &mut Builder) -> Res<()> {
    let has_none = working().and(field("user_id").is_empty());
    let is_closed = working()
        .and(field("user_id").is_set())
        .and(field("user_id.active").eq(false));
    b.extend(MODEL)
        .action(
            of_admin(Action::new("give_account", "계정 만들기", give))
                .visible_when(has_none.clone()),
        )
        .action(
            of_admin(Action::new("link_account", "있는 계정 잇기", link)).visible_when(has_none),
        )
        .action(
            of_admin(Action::new("open_account", "계정 다시 열기", open)).visible_when(is_closed),
        )
        .action(
            of_admin(Action::new("unlink_account", "계정 떼기", unlink))
                .visible_when(field("user_id").is_set())
                .ask(
                    "계정과 사원을 나눌까요? 계정은 그대로 남고, 퇴사해도 저절로 막히지 않습니다.",
                ),
        )
        .done()
}

/// They change the account and the link to it, but nothing else of the employee.
fn of_admin(action: Action) -> Action {
    action.groups(&[SYSTEM]).sudo().read_only()
}

fn give(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let id = only_one(ids)?;
    let (login, password) = (args.text("login"), args.text("password"));
    let login = login.trim();
    if login.is_empty() {
        return Err(refuse("'로그인'을 적어 주십시오."));
    }
    if password.is_empty() {
        return Err(refuse("'첫 비밀번호'를 적어 주십시오."));
    }
    let company = company_of(tx, id)?;
    let vals = vals! {
        "name" => tx.text(MODEL, id, "name")?,
        "login" => login,
        "password" => password,
        "email" => tx.text(MODEL, id, "email")?,
        "phone" => tx.text(MODEL, id, "phone")?,
        "company_id" => company,
        "company_ids" => vec![company],
    };
    let account = tx.create(user::MODEL, vals)?;
    tx.set(MODEL, id, "user_id", account)?;
    Ok(Outcome::Notice(format!(
        "'{login}' 계정을 만들었습니다. 할 일에 맞는 권한은 사용자 화면에서 더하십시오."
    )))
}

fn link(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let id = only_one(ids)?;
    let account = args
        .link("user")
        .map_err(|_| refuse("'계정'을 고르십시오."))?;
    // The dialog offers nothing else, but the answer comes from outside.
    let is_open = tx.exists(user::MODEL, account)?
        && tx.flag(user::MODEL, account, "active")?
        && tx.text(user::MODEL, account, "login")? != user::SYSTEM_LOGIN;
    if !is_open {
        return Err(refuse("'계정'은 사용 중인 것이어야 합니다."));
    }
    let company = company_of(tx, id)?;
    must_work_in(tx, account, company)?;
    tx.set(MODEL, id, "user_id", account)?;
    let login = tx.text(user::MODEL, account, "login")?;
    Ok(Outcome::Notice(format!("'{login}' 계정을 이었습니다.")))
}

fn open(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let id = only_one(ids)?;
    let password = args.text("password");
    if password.is_empty() {
        return Err(refuse("'새 비밀번호'를 적어 주십시오."));
    }
    let Some(account) = tx.link(MODEL, id, "user_id")? else {
        return Err(refuse("이 사원에게는 계정이 없습니다."));
    };
    // It may still hold a company that was left, or lack this one.
    let company = company_of(tx, id)?;
    let jobs = leave::companies_of(tx, account)?;
    leave::keep_companies(tx, account, jobs, company)?;
    let opened = vals! { "active" => true, "password" => password };
    tx.write(user::MODEL, &[account], opened)?;
    tx.post(user::MODEL, account, "계정을 다시 열었습니다.")?;
    Ok(Outcome::Notice(
        "계정을 다시 열었습니다. 전에 가졌던 권한이 그대로인지 확인하십시오.".to_string(),
    ))
}

fn unlink(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let id = only_one(ids)?;
    tx.set(MODEL, id, "user_id", Value::Null)?;
    Ok(Outcome::Notice("계정을 떼었습니다.".to_string()))
}

fn company_of(tx: &mut Tx, id: i64) -> Res<i64> {
    let company = tx.link(MODEL, id, "company_id")?;
    company.ok_or_else(|| refuse("'회사'를 먼저 정해 주십시오."))
}

pub(crate) fn must_work_in(tx: &mut Tx, account: i64, company: i64) -> Res<()> {
    let theirs = tx.links(user::MODEL, account, "company_ids")?;
    if theirs.contains(&company) {
        return Ok(());
    }
    let login = tx.text(user::MODEL, account, "login")?;
    Err(Error::Invalid(format!(
        "'{login}' 계정은 이 사원의 회사에서 일하지 않습니다. 사용자의 '일하는 회사'를 먼저 확인하십시오."
    )))
}

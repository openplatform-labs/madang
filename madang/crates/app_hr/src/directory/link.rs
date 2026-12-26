//! Linking somebody in the directory with somebody here, which only an administrator does, and cutting such a link.

use super::run::{of_admin, refresh};
use super::{ITEM, PERSON, RUN};
use crate::employee::{self, must_work_in, only_one};
use crate::refuse;
use app_base::user;
use mbase::{Error, Res};
use mkernel::*;
use std::collections::BTreeSet;

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.extend(PERSON).on_delete(leave_rights).done()?;
    b.extend(employee::MODEL)
        .action(
            of_admin(Action::new("cut_link", "AD와 끊기", cut))
                .visible_when(field("is_linked").eq(true))
                .ask("AD와 끊을까요? 지금 값과 권한은 그대로 남고, 앞으로는 마당에서 고칩니다. AD에 남아 있으면 다음 동기화가 다시 이을지 묻습니다."),
        )
        .done()
}

/// What the directory has given belongs to the administrators from now on.
fn leave_rights(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if let Some(account) = tx.link(PERSON, *id, "employee_id.user_id")? {
            let none = vec![Cmd::Clear];
            tx.set(user::MODEL, account, "directory_group_ids", none)?;
        }
    }
    Ok(())
}

fn cut(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let id = only_one(ids)?;
    let links = tx.links(employee::MODEL, id, "link_ids")?;
    tx.delete(PERSON, &links)?;
    tx.post(employee::MODEL, id, "AD와 끊었습니다.")?;
    Ok(Outcome::Notice("AD와 끊었습니다.".to_string()))
}

pub(super) fn link_items(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let mut waiting = BTreeSet::new();
    for id in ids {
        let run = tx.link(ITEM, *id, "run_id")?;
        let run = run.ok_or_else(|| Error::Bug(format!("the item {id} has no run")))?;
        link(tx, *id)?;
        tx.set(ITEM, *id, "is_open", false)?;
        if tx.text(RUN, run, "state")? == "waiting" {
            waiting.insert(run);
        }
    }
    for run in &waiting {
        refresh(tx, *run)?;
    }
    Ok(match waiting.first() {
        // The items are others now.
        Some(run) => Outcome::open(RUN, *run),
        None => Outcome::Notice("이었습니다. 다음 동기화가 AD의 값을 옮깁니다.".to_string()),
    })
}

fn link(tx: &mut Tx, item: i64) -> Res<()> {
    let account = tx.link(ITEM, item, "account_id")?;
    let employee = match tx.link(ITEM, item, "match_id")? {
        Some(employee) => {
            free(tx, employee)?;
            employee
        }
        None => {
            let vals = vals! {
                "name" => tx.text(ITEM, item, "name")?,
                "company_id" => tx.link(ITEM, item, "company_id")?,
            };
            tx.create(employee::MODEL, vals)?
        }
    };
    if tx.link(employee::MODEL, employee, "user_id")?.is_none()
        && let Some(account) = account
    {
        let company = tx.link(employee::MODEL, employee, "company_id")?;
        must_work_in(tx, account, company.unwrap_or(0))?;
        tx.set(employee::MODEL, employee, "user_id", account)?;
    }
    let vals = vals! {
        "directory_id" => tx.link(ITEM, item, "run_id.directory_id")?,
        "key" => tx.text(ITEM, item, "key")?,
        "employee_id" => employee,
    };
    tx.create(PERSON, vals)?;
    tx.post(employee::MODEL, employee, "AD의 사람과 이었습니다.")?;
    Ok(())
}

/// Somebody who left and was hired again has another id in the directory than before.
fn free(tx: &mut Tx, employee: i64) -> Res<()> {
    let old = tx.links(employee::MODEL, employee, "link_ids")?;
    if old.is_empty() {
        return Ok(());
    }
    if tx.text(employee::MODEL, employee, "state")? != "left" {
        let name = tx.text(employee::MODEL, employee, "name")?;
        return Err(refuse(&format!(
            "{name} 님은 이미 AD의 다른 사람과 이어져 있습니다."
        )));
    }
    tx.delete(PERSON, &old)
}

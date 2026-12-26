//! Leaving and coming back. The account ends with the last job, and only an administrator opens it again.

use super::{MODEL, only_one, working};
use crate::{MANAGER, refuse};
use app_base::{SYSTEM, user};
use mbase::{Date, Res};
use mkernel::*;

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .action(
            Action::new("leave", "퇴사 처리", leave)
                .visible_when(working())
                .groups(&[MANAGER]),
        )
        .action(
            Action::new("come_back", "다시 재직으로", come_back)
                .visible_when(field("state").eq("left"))
                .groups(&[MANAGER]),
        )
        .done()
}

/// The program does nothing by itself on a later day, so the day is never one to come.
fn day_of(tx: &mut Tx, args: &Vals, name: &str, label: &str) -> Res<Date> {
    let Value::Date(day) = args.value(name) else {
        return Err(refuse(&format!("'{label}'을 적어 주십시오.")));
    };
    if day > tx.today() {
        return Err(refuse(&format!(
            "'{label}'은 오늘까지입니다. 그날이 되면 처리해 주십시오."
        )));
    }
    Ok(day)
}

fn leave(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let id = only_one(ids)?;
    let day = day_of(tx, args, "date", "퇴사일")?;
    tx.write(MODEL, &[id], vals! { "state" => "left", "left_on" => day })?;
    let name = tx.text(MODEL, id, "name")?;
    let text = match end_access(tx, id)? {
        Access::Closed => format!("{name} 님을 퇴사로 바꾸고 계정을 막았습니다."),
        Access::Elsewhere => format!(
            "{name} 님을 퇴사로 바꾸고 계정에서 이 회사를 뺐습니다. 다른 회사에 재직 중이어서 계정은 열려 있습니다."
        ),
        Access::Unchanged => format!("{name} 님을 퇴사로 바꾸었습니다."),
    };
    Ok(Outcome::Notice(text))
}

/// What leaving did to the account.
enum Access {
    Closed,
    /// It lost this company and stays open for a job in another one.
    Elsewhere,
    Unchanged,
}

fn end_access(tx: &mut Tx, id: i64) -> Res<Access> {
    let may_end_all = tx.has_group(SYSTEM)?;
    let me = tx.uid();
    tx.sudo(|tx| {
        let Some(account) = tx.link(MODEL, id, "user_id")? else {
            return Ok(Access::Unchanged);
        };
        let left = tx.link(MODEL, id, "company_id")?;
        let theirs = tx.links(user::MODEL, account, "company_ids")?;
        let is_open = tx.flag(user::MODEL, account, "active")?;
        let still = companies_of(tx, account)?;
        // Also of a closed account, since somebody may open it again.
        let has_left = left.is_some_and(|left| theirs.contains(&left));
        let rest: Vec<i64> = theirs
            .into_iter()
            .filter(|one| Some(*one) != left)
            .collect();
        let next = still.into_iter().find(|one| rest.contains(one));
        let has_access = if next.is_some() { has_left } else { is_open };
        if !has_access {
            return Ok(Access::Unchanged);
        }
        if account == me {
            return Err(refuse(
                "자기 자신은 퇴사로 바꿀 수 없습니다. 다른 사람에게 부탁해 주십시오.",
            ));
        }
        if !may_end_all && user::members(tx, SYSTEM)?.contains(&account) {
            return Err(refuse(
                "시스템 관리자입니다. 관리 창구에서 먼저 시스템 관리자 그룹을 빼 주십시오.",
            ));
        }
        if let Some(next) = next {
            keep_companies(tx, account, rest, next)?;
            tx.post(user::MODEL, account, "퇴사한 회사를 계정에서 뺐습니다.")?;
            return Ok(if is_open {
                Access::Elsewhere
            } else {
                Access::Unchanged
            });
        }
        // Without the old password nobody comes back with it.
        let closed = vals! { "active" => false, "password" => "" };
        tx.write(user::MODEL, &[account], closed)?;
        tx.post(user::MODEL, account, "퇴사로 계정을 막았습니다.")?;
        Ok(Access::Closed)
    })
}

/// Where the person of this account works now.
pub(crate) fn companies_of(tx: &mut Tx, account: i64) -> Res<Vec<i64>> {
    let mut companies = Vec::new();
    for job in tx.search(MODEL, field("user_id").eq(account).and(working()))? {
        companies.extend(tx.link(MODEL, job, "company_id")?);
    }
    Ok(companies)
}

/// The account gets exactly these companies, and starts in `next` if its own one is no longer among them.
pub(crate) fn keep_companies(tx: &mut Tx, account: i64, these: Vec<i64>, next: i64) -> Res<()> {
    let first = tx.link(user::MODEL, account, "company_id")?;
    let first = first.filter(|one| these.contains(one)).unwrap_or(next);
    let vals = vals! { "company_id" => first, "company_ids" => vec![Cmd::Set(these)] };
    tx.write(user::MODEL, &[account], vals)
}

fn come_back(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let id = only_one(ids)?;
    let mut back = vals! { "state" => "working", "left_on" => Value::Null };
    if !matches!(args.value("hired_on"), Value::Null) {
        back = back.set("hired_on", day_of(tx, args, "hired_on", "입사일")?);
    }
    tx.write(MODEL, &[id], back)?;
    let name = tx.text(MODEL, id, "name")?;
    let more = tx.sudo(|tx| {
        let Some(account) = tx.link(MODEL, id, "user_id")? else {
            return Ok("");
        };
        if !tx.flag(user::MODEL, account, "active")? {
            return Ok(" 막힌 계정은 시스템 관리자가 다시 엽니다.");
        }
        let company = tx.link(MODEL, id, "company_id")?;
        let theirs = tx.links(user::MODEL, account, "company_ids")?;
        if company.is_some_and(|company| !theirs.contains(&company)) {
            return Ok(" 계정의 '일하는 회사'에는 시스템 관리자가 이 회사를 다시 더합니다.");
        }
        Ok("")
    })?;
    Ok(Outcome::Notice(format!(
        "{name} 님을 재직으로 바꾸었습니다.{more}"
    )))
}

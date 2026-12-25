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
    let text = if close_account(tx, id)? {
        format!("{name} 님을 퇴사로 바꾸고 계정을 막았습니다.")
    } else {
        format!("{name} 님을 퇴사로 바꾸었습니다.")
    };
    Ok(Outcome::Notice(text))
}

/// Whether there was an account to close. One that still belongs to a job in another company stays open.
fn close_account(tx: &mut Tx, id: i64) -> Res<bool> {
    let may_close_all = tx.has_group(SYSTEM)?;
    let me = tx.uid();
    tx.sudo(|tx| {
        let Some(account) = tx.link(MODEL, id, "user_id")? else {
            return Ok(false);
        };
        let is_open = tx.flag(user::MODEL, account, "active")?;
        let elsewhere = field("user_id").eq(account).and(working());
        if !is_open || tx.find(MODEL, elsewhere)?.is_some() {
            return Ok(false);
        }
        if account == me {
            return Err(refuse(
                "자기 자신은 퇴사로 바꿀 수 없습니다. 다른 사람에게 부탁해 주십시오.",
            ));
        }
        if !may_close_all && user::members(tx, SYSTEM)?.contains(&account) {
            return Err(refuse(
                "시스템 관리자의 퇴사는 다른 시스템 관리자가 처리해야 합니다.",
            ));
        }
        // Without the old password nobody comes back with it.
        let closed = vals! { "active" => false, "password" => "" };
        tx.write(user::MODEL, &[account], closed)?;
        tx.post(user::MODEL, account, "퇴사로 계정을 막았습니다.")?;
        Ok(true)
    })
}

fn come_back(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let id = only_one(ids)?;
    let mut back = vals! { "state" => "working", "left_on" => Value::Null };
    if !matches!(args.value("hired_on"), Value::Null) {
        back = back.set("hired_on", day_of(tx, args, "hired_on", "입사일")?);
    }
    tx.write(MODEL, &[id], back)?;
    let name = tx.text(MODEL, id, "name")?;
    let has_closed = tx.sudo(|tx| {
        Ok(tx.link(MODEL, id, "user_id")?.is_some() && !tx.flag(MODEL, id, "user_id.active")?)
    })?;
    let more = if has_closed {
        " 막힌 계정은 시스템 관리자가 다시 엽니다."
    } else {
        ""
    };
    Ok(Outcome::Notice(format!(
        "{name} 님을 재직으로 바꾸었습니다.{more}"
    )))
}

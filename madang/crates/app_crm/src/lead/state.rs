//! Open, won, lost, and back.

use super::rules::{one, title};
use super::{MODEL, OPEN};
use crate::{lost_reason, refuse, stage};
use app_base::partner;
use mbase::{Error, Res};
use mcalc::ledger::{self, Document, State};
use mkernel::*;

pub(super) const LOSE_DIALOG: &str = "crm.lose";

/// The customers have decided for us. `app_sale` calls it when an order is confirmed.
pub fn win(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let today = tx.today();
    for id in ids {
        check(tx, *id, State::Won)?;
        let Some(customer) = tx.link(MODEL, *id, "partner_id.commercial_id")? else {
            return Err(Error::Invalid(format!(
                "'{}'에는 거래처가 없습니다. 거래처를 정한 뒤에 수주로 바꾸십시오.",
                title(tx, *id)?
            )));
        };
        close(tx, *id, State::Won, vals! { "closed_on" => today })?;
        tx.sudo(|tx| {
            if tx.flag(partner::MODEL, customer, "is_customer")? {
                return Ok(());
            }
            tx.set(partner::MODEL, customer, "is_customer", true)
        })?;
    }
    Ok(())
}

pub fn lose(tx: &mut Tx, ids: &[i64], reason: i64, note: &str) -> Res<()> {
    let today = tx.today();
    for id in ids {
        check(tx, *id, State::Lost)?;
        let vals = vals! { "closed_on" => today, "lost_reason_id" => reason };
        close(tx, *id, State::Lost, vals)?;
        if !note.is_empty() {
            tx.post(MODEL, *id, note)?;
        }
    }
    Ok(())
}

/// Back into the stage in which it ended. Its probability is that of the stage again.
pub fn reopen(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        check(tx, *id, State::Open)?;
        let vals = vals! {
            "state" => ledger::code(State::Open),
            "closed_on" => Value::Null,
            "lost_reason_id" => Value::Null,
        };
        tx.write(MODEL, &[*id], vals)?;
    }
    Ok(())
}

fn check(tx: &mut Tx, id: i64, to: State) -> Res<()> {
    let from = tx.text(MODEL, id, "state")?;
    let from = ledger::from_code(&from)
        .ok_or_else(|| Error::Bug(format!("{MODEL} has no state {from}")))?;
    ledger::check_move(Document::Lead, from, to)
}

/// Nothing is left to be done.
fn close(tx: &mut Tx, id: i64, state: State, vals: Vals) -> Res<()> {
    let vals = vals
        .set("state", ledger::code(state))
        .set("next_action", Value::Null)
        .set("next_date", Value::Null);
    tx.write(MODEL, &[id], vals)
}

pub(super) fn win_action(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    win(tx, ids)?;
    done(tx, ids, "수주로 마쳤습니다.")
}

pub(super) fn lose_action(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let reason = args
        .link("reason")
        .map_err(|_| refuse("'실주 사유'를 고르십시오."))?;
    lose(tx, ids, reason, args.text("note").trim())?;
    let reason = tx.label(lost_reason::MODEL, reason)?;
    done(tx, ids, &format!("실주로 닫았습니다: {reason}"))
}

pub(super) fn reopen_action(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    reopen(tx, ids)?;
    done(tx, ids, "되살렸습니다. 다음 행동을 정하십시오.")
}

/// A card is dropped on a column, or a step above the form is pressed.
pub(super) fn move_action(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let (id, to) = (one(ids)?, args.link("value")?);
    let is_open = tx.text(MODEL, id, "state")? == OPEN;
    let result = tx.text(stage::MODEL, to, "result")?;
    if result != OPEN && !is_open {
        return Err(refuse("이미 끝난 기회입니다. 먼저 되살리십시오."));
    }
    if to == stage::won(tx)? {
        return win_action(tx, ids, args);
    }
    if to == stage::lost(tx)? {
        return Ok(Outcome::Dialog {
            name: LOSE_DIALOG.to_string(),
            args: Vals::new(),
        });
    }
    if !is_open {
        reopen(tx, ids)?;
    }
    tx.set(MODEL, id, "stage_id", to)?;
    Ok(Outcome::Done)
}

fn done(tx: &mut Tx, ids: &[i64], text: &str) -> Res<Outcome> {
    Ok(Outcome::Notice(match ids {
        [id] => format!("'{}' {text}", title(tx, *id)?),
        _ => format!("{}건을 {text}", ids.len()),
    }))
}

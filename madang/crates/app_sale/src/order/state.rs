//! From the quotation to the order and back. The functions run with the rights of the user as far as the order goes;
//! what follows from it in other modules needs none.

use super::guard;
use super::{CONFIRMED, MODEL, items};
use crate::{billing, credit, delivery, line, refuse};
use app_base::partner;
use mbase::{Date, Error, Res};
use mcalc::ledger::{self, Document, State};
use mkernel::*;

/// The customer has the quotation now.
pub fn send(tx: &mut Tx, order: i64) -> Res<()> {
    guard::check_lines(tx, order)?;
    go(tx, order, State::Sent, vals! {})
}

/// Makes an order of a quotation: its prices are fixed and its goods are planned for delivery. Without questions, also
/// if the quotation has expired or the customer owes too much. The chance that it came from stays as it is, see `app_crm::lead::win`.
pub fn confirm(tx: &mut Tx, order: i64) -> Res<()> {
    let today = tx.today();
    confirm_on(tx, order, today)
}

/// The same on another day, for the demo.
pub(crate) fn confirm_on(tx: &mut Tx, order: i64, date: Date) -> Res<()> {
    tx.together(|tx| {
        check(tx, order)?;
        let is_over = credit::would_exceed(tx, order)?;
        go(
            tx,
            order,
            State::Confirmed,
            vals! { "confirmed_on" => date },
        )?;
        tx.sudo(|tx| tx.set(MODEL, order, "agreed_on", date))?;
        for id in items(tx, order)? {
            line::fix_price(tx, id)?;
        }
        if is_over {
            credit::note(tx, order)?;
        }
        tx.sudo(|tx| {
            if let Some(customer) = tx.link(MODEL, order, "commercial_id")?
                && !tx.flag(partner::MODEL, customer, "is_customer")?
            {
                tx.set(partner::MODEL, customer, "is_customer", true)?;
            }
            delivery::cover_all(tx, order)
        })
    })
}

/// Whether the quotation can become an order.
pub(super) fn check(tx: &mut Tx, order: i64) -> Res<()> {
    guard::check_lines(tx, order)?;
    guard::check_used(tx, order)
}

/// Gives an order up. What is planned or drafted for it goes with it; what has really gone out or is in the books has to
/// come back first.
pub fn cancel(tx: &mut Tx, order: i64) -> Res<()> {
    if tx.flag(MODEL, order, "is_locked")? {
        return Err(refuse(
            "잠근 주문은 취소할 수 없습니다. 먼저 잠금을 푸십시오.",
        ));
    }
    tx.together(|tx| {
        let was_confirmed = tx.text(MODEL, order, "state")? == CONFIRMED;
        if was_confirmed {
            tx.sudo(|tx| {
                check_returned(tx, order)?;
                billing::drop_drafts(tx, order)?;
                let lines = tx.links(MODEL, order, "line_ids")?;
                delivery::cancel_open(tx, &lines)
            })?;
        }
        for id in items(tx, order)? {
            line::fix_price(tx, id)?;
        }
        go(tx, order, State::Cancelled, vals! { "is_closed" => false })
    })
}

/// A cancelled order becomes a quotation again. Its prices stay; "가격 다시 계산" brings those of today.
pub fn reset(tx: &mut Tx, order: i64) -> Res<()> {
    let today = tx.today();
    tx.together(|tx| {
        let vals = vals! { "confirmed_on" => Value::Null, "date" => today };
        go(tx, order, State::Draft, vals)?;
        tx.sudo(|tx| tx.set(MODEL, order, "agreed_on", Value::Null))
    })
}

/// Nobody changes the lines of a locked order.
pub fn lock(tx: &mut Tx, order: i64) -> Res<()> {
    if tx.text(MODEL, order, "state")? != CONFIRMED {
        return Err(refuse("확정한 주문만 잠글 수 있습니다."));
    }
    tx.set(MODEL, order, "is_locked", true)
}

pub fn unlock(tx: &mut Tx, order: i64) -> Res<()> {
    tx.set(MODEL, order, "is_locked", false)
}

fn check_returned(tx: &mut Tx, order: i64) -> Res<()> {
    let name = tx.text(MODEL, order, "name")?;
    for id in items(tx, order)? {
        if tx.flag(line::MODEL, id, "is_goods")? && !tx.dec(line::MODEL, id, "delivered")?.is_zero()
        {
            return Err(Error::Invalid(format!(
                "{name}에는 이미 나간 물건이 있습니다. 먼저 반품을 받으십시오."
            )));
        }
    }
    if billing::has_posted(tx, order)? {
        return Err(Error::Invalid(format!(
            "{name}에는 전기한 송장이 있습니다. 먼저 환불하십시오."
        )));
    }
    Ok(())
}

fn go(tx: &mut Tx, order: i64, to: State, vals: Vals) -> Res<()> {
    let from = tx.text(MODEL, order, "state")?;
    let from = ledger::from_code(&from)
        .ok_or_else(|| Error::Bug(format!("{MODEL} has no state {from}")))?;
    ledger::check_move(Document::Sale, from, to)?;
    tx.write(MODEL, &[order], vals.set("state", ledger::code(to)))
}

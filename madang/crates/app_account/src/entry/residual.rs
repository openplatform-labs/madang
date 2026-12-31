//! What is still open, from the matches alone.

use super::kind::Kind;
use super::{LINE, MODEL, held};
use crate::matching;
use mbase::{Date, Dec, Res};
use mcalc::payment::{self, MatchedWith, PaymentState};
use mkernel::*;

pub(super) const STATES: [(&str, &str); 4] = [
    ("not_paid", "미결"),
    ("partial", "일부 결제"),
    ("paid", "완결"),
    ("reversed", "환불됨"),
];

pub(super) fn of_lines(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let (mut own, mut foreign) = (Dec::ZERO, Dec::ZERO);
        let is_posted = tx.text(LINE, *id, "state")? == "posted";
        if is_posted
            && tx.link(LINE, *id, "account_id")?.is_some()
            && tx.flag(LINE, *id, "account_id.can_match")?
        {
            own = tx.dec(LINE, *id, "balance")?;
            foreign = tx.dec(LINE, *id, "amount_currency")?;
            for matched in tx.links(LINE, *id, "debit_match_ids")? {
                own = own.sub(tx.dec(matching::MODEL, matched, "amount")?)?;
                foreign = foreign.sub(tx.dec(matching::MODEL, matched, "amount_currency")?)?;
            }
            for matched in tx.links(LINE, *id, "credit_match_ids")? {
                own = own.add(tx.dec(matching::MODEL, matched, "amount")?)?;
                foreign = foreign.add(tx.dec(matching::MODEL, matched, "amount_currency")?)?;
            }
        }
        tx.assign(LINE, *id, "residual", own)?;
        tx.assign(LINE, *id, "residual_currency", foreign)?;
        let is_open = !own.is_zero() || !foreign.is_zero();
        tx.assign(LINE, *id, "is_open", is_open)?;
    }
    Ok(())
}

/// Of invoices, bills and refunds. Other entries are never paid.
pub(super) fn of_documents(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let kind = Kind::of(tx, *id)?;
        let is_posted = tx.text(MODEL, *id, "state")? == "posted";
        if !is_posted || !kind.is_document() {
            tx.assign(MODEL, *id, "residual", Dec::ZERO)?;
            tx.assign(MODEL, *id, "payment_state", Value::Null)?;
            tx.assign(MODEL, *id, "next_due", Value::Null)?;
            tx.assign(MODEL, *id, "held_open", Dec::ZERO)?;
            continue;
        }
        let mut residual = Dec::ZERO;
        let mut waiting = Dec::ZERO;
        let mut next: Option<Date> = None;
        let mut matched = Vec::new();
        for line in tx.links(MODEL, *id, "line_ids")? {
            if tx.text(LINE, line, "kind")? != "due" {
                continue;
            }
            let open = tx.dec(LINE, line, "residual_currency")?.abs()?;
            residual = residual.add(open)?;
            match held::day(tx, line)? {
                None => waiting = waiting.add(open)?,
                Some(due) if !open.is_zero() => next = Some(next.map_or(due, |next| next.min(due))),
                Some(_) => {}
            }
            matched.extend(matched_with(tx, line, kind)?);
        }
        let state = match payment::state(residual, &matched) {
            PaymentState::NotPaid => "not_paid",
            PaymentState::Partial => "partial",
            PaymentState::Paid => "paid",
            PaymentState::Reversed => "reversed",
        };
        tx.assign(MODEL, *id, "residual", residual)?;
        tx.assign(MODEL, *id, "payment_state", state)?;
        tx.assign(MODEL, *id, "next_due", next)?;
        tx.assign(MODEL, *id, "held_open", waiting)?;
    }
    Ok(())
}

/// Whom the line was matched with. The settling of an exchange difference says nothing about who paid.
fn matched_with(tx: &mut Tx, line: i64, kind: Kind) -> Res<Vec<MatchedWith>> {
    let mut found = Vec::new();
    for (matches, other) in [
        ("debit_match_ids", "credit_move_id"),
        ("credit_match_ids", "debit_move_id"),
    ] {
        for matched in tx.links(LINE, line, matches)? {
            if tx.flag(matching::MODEL, matched, "is_exchange")? {
                continue;
            }
            let other = tx.text(matching::MODEL, matched, &format!("{other}.kind"))?;
            let is_refund = Kind::from_code(&other).is_some_and(|other| other.is_refund());
            found.push(if is_refund && !kind.is_refund() {
                MatchedWith::Refund
            } else {
                MatchedWith::Payment
            });
        }
    }
    Ok(found)
}

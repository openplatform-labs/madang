//! Back to a draft, and giving up.

use super::kind::Kind;
use super::{LINE, MODEL, check_payment_kept, company_of};
use crate::{refuse, settings};
use mbase::{Dec, Error, Res};
use mcalc::ledger::{self, Document, State};
use mkernel::*;

pub(super) fn reset(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    for id in ids {
        unpost(tx, *id)?;
    }
    Ok(Outcome::Done)
}

pub(super) fn cancel(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    for id in ids {
        give_up(tx, *id)?;
    }
    Ok(Outcome::Done)
}

/// Cancels a draft. A number that it has stays with it.
pub(crate) fn give_up(tx: &mut Tx, id: i64) -> Res<()> {
    go(tx, id, State::Cancelled)
}

/// Makes a draft of what is posted or cancelled. Only as long as nobody counts on it: its period is open, none of it is
/// matched and no other entry takes it back. The number stays.
pub(crate) fn unpost(tx: &mut Tx, id: i64) -> Res<()> {
    if tx.text(MODEL, id, "state")? == ledger::code(State::Posted) {
        check_payment_kept(tx, id)?;
        let company = company_of(tx, id)?;
        if let Some(date) = tx.date(MODEL, id, "date")? {
            settings::check_open(tx, company, date)?;
        }
        let matched = field("move_id").eq(id).and(
            field("debit_match_ids")
                .is_set()
                .or(field("credit_match_ids").is_set()),
        );
        if tx.count(LINE, matched)? > 0 {
            let name = tx.text(MODEL, id, "name")?;
            return Err(Error::Invalid(format!(
                "{name}에 맞춘 수금, 지급, 환불이 있습니다. 먼저 맞춤을 풀어 주십시오."
            )));
        }
        keep_reversed(tx, id)?;
    }
    go(tx, id, State::Draft)?;
    if Kind::of(tx, id)?.is_document() {
        let made = field("move_id")
            .eq(id)
            .and(field("kind").is_in(["tax", "due"]));
        let made = tx.search(LINE, made)?;
        tx.delete(LINE, &made)?;
        let items = tx.links(MODEL, id, "item_ids")?;
        let vals = vals! {
            "debit" => Dec::ZERO,
            "credit" => Dec::ZERO,
            "amount_currency" => Dec::ZERO,
        };
        tx.write(LINE, &items, vals)?;
    }
    Ok(())
}

/// Without the one entry, the other one would take back what is not there.
fn keep_reversed(tx: &mut Tx, id: i64) -> Res<()> {
    let back = field("reversed_id")
        .eq(id)
        .and(field("state").ne("cancelled"));
    let items = field("refund_of.item_of")
        .eq(id)
        .and(field("state").ne("cancelled"));
    if tx.count(MODEL, back)? > 0 || tx.count(LINE, items)? > 0 {
        let name = tx.text(MODEL, id, "name")?;
        return Err(Error::Invalid(if Kind::of(tx, id)?.is_document() {
            format!("{name}에는 환불이 있습니다. 환불을 먼저 취소해 주십시오.")
        } else {
            format!("{name}은(는) 이미 역분개했습니다. 새로 적어 주십시오.")
        }));
    }
    Ok(())
}

fn go(tx: &mut Tx, id: i64, to: State) -> Res<()> {
    let from = tx.text(MODEL, id, "state")?;
    let from = ledger::from_code(&from).ok_or_else(|| refuse("알 수 없는 상태입니다."))?;
    ledger::check_move(Document::Entry, from, to)?;
    let vals = vals! { "state" => ledger::code(to), "seal" => "" };
    tx.write(MODEL, &[id], vals)
}

/// A number that is gone would leave a gap.
pub(super) fn before_delete(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let name = tx.text(MODEL, *id, "name")?;
        if !name.is_empty() {
            return Err(Error::Invalid(format!(
                "번호가 붙은 전표({name})는 지울 수 없습니다. 취소해 주십시오."
            )));
        }
    }
    Ok(())
}

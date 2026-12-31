//! Debit and credit, and the amount in the currency of the line.

use super::*;
use crate::entry::held;

pub(super) fn label(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut parts = Vec::new();
        for path in ["number", "what"] {
            parts.push(tx.text(LINE, *id, path)?);
        }
        if parts.iter().all(|part| part.is_empty()) && tx.link(LINE, *id, "account_id")?.is_some() {
            parts.push(tx.text(LINE, *id, "account_id.label")?);
        }
        parts.retain(|part| !part.is_empty());
        tx.assign(LINE, *id, "label", parts.join(" "))?;
    }
    Ok(())
}

/// Nobody waits for what is settled.
pub(super) fn open_due(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let due = if tx.flag(LINE, *id, "is_open")? {
            Value::from(held::day(tx, *id)?)
        } else {
            Value::Null
        };
        tx.assign(LINE, *id, "open_due", due)?;
    }
    Ok(())
}

pub(super) fn balance(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let debit = tx.dec(LINE, *id, "debit")?;
        let balance = debit.sub(tx.dec(LINE, *id, "credit")?)?;
        tx.assign(LINE, *id, "balance", balance)?;
    }
    Ok(())
}

/// Debit and credit for a balance.
pub(crate) fn sides(balance: Dec) -> Res<(Dec, Dec)> {
    Ok(if balance.is_negative() {
        (Dec::ZERO, balance.neg()?)
    } else {
        (balance, Dec::ZERO)
    })
}

pub(super) fn usual_currency(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut found = None;
        if tx.link(LINE, *id, "item_of")?.is_some() {
            found = tx.link(LINE, *id, "item_of.currency_id")?;
        } else if tx.link(LINE, *id, "account_id")?.is_some() {
            found = tx.link(LINE, *id, "account_id.currency_id")?;
        }
        if found.is_none() && tx.link(LINE, *id, "move_id")?.is_some() {
            found = tx.link(LINE, *id, "move_id.company_currency_id")?;
        }
        tx.assign(LINE, *id, "currency_id", found)?;
    }
    Ok(())
}

/// In the currency of the company both amounts are the same. In another one somebody has to say it.
pub(super) fn own_amount(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let own = tx.link(LINE, *id, "company_currency_id")?;
        if own.is_some() && own == tx.link(LINE, *id, "currency_id")? {
            let debit = tx.dec(LINE, *id, "debit")?;
            let balance = debit.sub(tx.dec(LINE, *id, "credit")?)?;
            tx.assign(LINE, *id, "amount_currency", balance)?;
        }
    }
    Ok(())
}

/// A new line of a general entry starts with what is missing between debit and credit. Most entries end with it.
pub(super) fn propose_rest(tx: &mut Tx, id: i64) -> Res<()> {
    let Some(entry) = tx.link(LINE, id, "move_id")? else {
        return Ok(());
    };
    if !tx.is_new(LINE, id)? || Kind::of(tx, entry)?.is_document() {
        return Ok(());
    }
    let is_typed = !tx.dec(LINE, id, "debit")?.is_zero() || !tx.dec(LINE, id, "credit")?.is_zero();
    // An amount in another currency is for the user to say.
    let is_foreign =
        tx.link(LINE, id, "currency_id")? != tx.link(LINE, id, "company_currency_id")?;
    let gap = tx.dec(MODEL, entry, "gap")?;
    if is_typed || is_foreign || gap.is_zero() {
        return Ok(());
    }
    let (debit, credit) = sides(gap.neg()?)?;
    tx.write(LINE, &[id], vals! { "debit" => debit, "credit" => credit })
}

fn one_side(tx: &mut Tx, id: i64, typed: &str, other: &str) -> Res<()> {
    if !tx.dec(LINE, id, typed)?.is_zero() && !tx.dec(LINE, id, other)?.is_zero() {
        tx.set(LINE, id, other, Dec::ZERO)?;
    }
    Ok(())
}

pub(super) fn debit_typed(tx: &mut Tx, id: i64) -> Res<()> {
    one_side(tx, id, "debit", "credit")
}

pub(super) fn credit_typed(tx: &mut Tx, id: i64) -> Res<()> {
    one_side(tx, id, "credit", "debit")
}

pub(super) fn convert_typed(tx: &mut Tx, id: i64) -> Res<()> {
    let (Some(foreign), Some(own)) = (
        tx.link(LINE, id, "currency_id")?,
        tx.link(LINE, id, "company_currency_id")?,
    ) else {
        return Ok(());
    };
    if foreign == own {
        return Ok(());
    }
    let date = tx.date(LINE, id, "move_id.date")?.unwrap_or(tx.today());
    let amount = tx.dec(LINE, id, "amount_currency")?;
    let (debit, credit) = sides(currency::convert(tx, amount, foreign, own, date)?)?;
    tx.write(LINE, &[id], vals! { "debit" => debit, "credit" => credit })
}

//! What an order still binds us to pay, for whoever has to know it before the bill is there.

use super::progress::{billed, is_live, own_unit, progress};
use super::{MODEL, is_by_amount, is_goods, parts};
use app_account::entry::LINE;
use app_base::currency;
use mbase::{Dec, Res, Round};
use mkernel::*;

/// The part of a line that is ordered and stands nowhere else yet, without tax and in the currency of the company. Goods
/// that are kept in stock leave it when they come, for then they are worth something there. Everything else leaves it
/// when its bill is posted, for then it is an expense. A draft changes nothing, and a refund opens it again.
///
/// Runs without the rights of the user.
pub fn promised(tx: &mut Tx, line: i64) -> Res<Dec> {
    tx.sudo(|tx| {
        if tx.text(MODEL, line, "state")? != "confirmed" {
            return Ok(Dec::ZERO);
        }
        let (open, whole) = if is_by_amount(tx, line)? {
            open_amount(tx, line)?
        } else {
            open_quantity(tx, line)?
        };
        if !open.is_positive() || !whole.is_positive() {
            return Ok(Dec::ZERO);
        }
        let amount = tx.dec(MODEL, line, "book_untaxed")?;
        if open == whole {
            return Ok(amount);
        }
        let own = tx.link(MODEL, line, "company_currency_id")?;
        let step = match own {
            Some(own) => currency::step(tx, own)?,
            None => Dec::ONE,
        };
        amount.mul_div(open, whole)?.round_step(step, Round::HalfUp)
    })
}

/// What is open and all of it, as the price of the line says it.
fn open_amount(tx: &mut Tx, line: i64) -> Res<(Dec, Dec)> {
    let whole = parts::price(tx, MODEL, line)?;
    let mut open = whole;
    for item in posted(tx, line)? {
        open = open.sub(parts::said(tx, item)?)?;
    }
    Ok((open, whole))
}

/// The same in the unit in which the product is counted.
fn open_quantity(tx: &mut Tx, line: i64) -> Res<(Dec, Dec)> {
    let Some(unit) = own_unit(tx, line)? else {
        return Ok((Dec::ZERO, Dec::ZERO));
    };
    let whole = tx.dec(MODEL, line, "needed")?;
    let known = progress(tx, line)?;
    let is_goods = is_goods(tx, line)?;
    if is_goods && tx.flag(MODEL, line, "product_id.is_stocked")? {
        return Ok((known.coming, whole));
    }
    // Goods that nobody expects any more will not be billed either.
    let is_received = is_goods && tx.text(MODEL, line, "basis")? == "received";
    let mut open = if is_received {
        known.coming.add(known.received)?
    } else {
        whole
    };
    for item in posted(tx, line)? {
        open = open.sub(billed(tx, item, unit)?)?;
    }
    Ok((open, whole))
}

fn posted(tx: &mut Tx, line: i64) -> Res<Vec<i64>> {
    let mut found = Vec::new();
    for item in tx.links(MODEL, line, "bill_item_ids")? {
        if is_live(tx, item)? && tx.text(LINE, item, "state")? == "posted" {
            found.push(item);
        }
    }
    Ok(found)
}

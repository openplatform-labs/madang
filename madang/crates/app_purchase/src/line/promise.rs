//! What an order still binds us to pay, for whoever has to know it before the bill is there.

use super::progress::{billed, is_live, own_unit, progress};
use super::{MODEL, is_by_amount, is_goods, parts};
use app_account::entry::LINE;
use app_base::currency;
use app_stock::moves;
use mbase::{Date, Dec, Res, Round};
use mkernel::*;

/// The part of a line that is ordered and stands nowhere else yet, without tax and in the currency of the company. Goods
/// that are kept in stock leave it when they come, for then they are worth something there. Everything else leaves it
/// when its bill is posted, for then it is an expense. A draft changes nothing, and a refund opens it again.
///
/// Runs without the rights of the user.
pub fn promised(tx: &mut Tx, line: i64) -> Res<Dec> {
    promised_on(tx, line, None)
}

/// The same at the end of a day: without what was ordered, received or billed later. Orders don't keep what they were
/// before somebody changed them, so an order counts as it is now, and one that is cancelled not at all.
pub fn promised_on(tx: &mut Tx, line: i64, day: Option<Date>) -> Res<Dec> {
    tx.sudo(|tx| {
        if tx.text(MODEL, line, "state")? != "confirmed" {
            return Ok(Dec::ZERO);
        }
        let ordered = tx.date(MODEL, line, "order_id.ordered_date")?;
        if is_later(ordered, day) {
            return Ok(Dec::ZERO);
        }
        let (open, whole) = if is_by_amount(tx, line)? {
            open_amount(tx, line, day)?
        } else {
            open_quantity(tx, line, day)?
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

fn is_later(date: Option<Date>, day: Option<Date>) -> bool {
    day.is_some_and(|day| date.is_some_and(|date| date > day))
}

/// What is open and all of it, as the price of the line says it.
fn open_amount(tx: &mut Tx, line: i64, day: Option<Date>) -> Res<(Dec, Dec)> {
    let whole = parts::price(tx, MODEL, line)?;
    let mut open = whole;
    for item in posted(tx, line, day)? {
        open = open.sub(parts::said(tx, item)?)?;
    }
    Ok((open, whole))
}

/// The same in the unit in which the product is counted.
fn open_quantity(tx: &mut Tx, line: i64, day: Option<Date>) -> Res<(Dec, Dec)> {
    let Some(unit) = own_unit(tx, line)? else {
        return Ok((Dec::ZERO, Dec::ZERO));
    };
    let whole = tx.dec(MODEL, line, "needed")?;
    let known = progress(tx, line)?;
    let is_goods = is_goods(tx, line)?;
    if is_goods && tx.flag(MODEL, line, "product_id.is_stocked")? {
        let since = came_after(tx, line, day)?;
        return Ok((known.coming.add(since)?, whole));
    }
    // Goods that nobody expects any more will not be billed either.
    let is_received = is_goods && tx.text(MODEL, line, "basis")? == "received";
    let mut open = if is_received {
        known.coming.add(known.received)?
    } else {
        whole
    };
    for item in posted(tx, line, day)? {
        open = open.sub(billed(tx, item, unit)?)?;
    }
    Ok((open, whole))
}

/// What came after the day and stayed, in the unit in which the product is counted.
fn came_after(tx: &mut Tx, line: i64, day: Option<Date>) -> Res<Dec> {
    let mut since = Dec::ZERO;
    for item in tx.links(MODEL, line, "move_ids")? {
        let is_done = tx.text(moves::MODEL, item, "state")? == "done";
        if !is_done || !is_later(tx.date(moves::MODEL, item, "done_date")?, day) {
            continue;
        }
        let done = tx.dec(moves::MODEL, item, "done")?;
        if tx.text(moves::MODEL, item, "source_id.kind")? == "supplier" {
            since = since.add(done)?;
        } else if tx.text(moves::MODEL, item, "target_id.kind")? == "supplier" {
            since = since.sub(done)?;
        }
    }
    Ok(since)
}

fn posted(tx: &mut Tx, line: i64, day: Option<Date>) -> Res<Vec<i64>> {
    let mut found = Vec::new();
    for item in tx.links(MODEL, line, "bill_item_ids")? {
        if is_live(tx, item)?
            && tx.text(LINE, item, "state")? == "posted"
            && !is_later(tx.date(LINE, item, "date")?, day)
        {
            found.push(item);
        }
    }
    Ok(found)
}

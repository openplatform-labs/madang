//! Refunds of an invoice or a bill. Each item of a refund knows the item that it takes back, so several refunds of one
//! invoice never come to more than the invoice.

mod limits;
mod source;

pub(super) use limits::prepare;
pub(crate) use source::sources;

use super::kind::Kind;
use super::{LINE, MODEL, company_of};
use crate::{refuse, settings};
use app_base::unit;
use mbase::{Date, Dec, Error, Res, Round};
use mkernel::*;
use std::collections::BTreeMap;

/// The items of which something is left to refund, with how much in their own unit. A draft of a refund takes away too.
pub(crate) fn refundable(tx: &mut Tx, id: i64) -> Res<Vec<(i64, Dec)>> {
    let mut found = Vec::new();
    for item in tx.links(MODEL, id, "item_ids")? {
        if tx.text(LINE, item, "kind")? != "item" {
            continue;
        }
        let left = left_of(tx, item)?;
        if !left.is_zero() {
            found.push((item, left));
        }
    }
    Ok(found)
}

/// What the refunds, also drafts, have left of an item, in its own unit.
fn left_of(tx: &mut Tx, item: i64) -> Res<Dec> {
    let mut left = tx.dec(LINE, item, "quantity")?;
    for back in tx.links(LINE, item, "refund_item_ids")? {
        if tx.text(LINE, back, "state")? != "cancelled" {
            left = left.sub(quantity_of(tx, back, item)?)?;
        }
    }
    left.round_digits(4)
}

/// A figure of an item that takes back. On an invoice, such an item has the other sign.
fn taken(tx: &mut Tx, back: i64, name: &str) -> Res<Dec> {
    let figure = tx.dec(LINE, back, name)?;
    match Kind::from_code(&tx.text(LINE, back, "move_kind")?) {
        Some(kind) if kind.is_refund() => Ok(figure),
        _ => figure.neg(),
    }
}

/// How much of the original an item takes back, in the unit of the original.
fn quantity_of(tx: &mut Tx, back: i64, original: i64) -> Res<Dec> {
    let quantity = taken(tx, back, "quantity")?;
    let from = tx.link(LINE, back, "unit_id")?;
    let to = tx.link(LINE, original, "unit_id")?;
    in_unit(tx, quantity, from, to)
}

/// Not rounded to the smallest quantity of the unit, so that parts of a dozen add up to a dozen.
fn in_unit(tx: &mut Tx, quantity: Dec, from: Option<i64>, to: Option<i64>) -> Res<Dec> {
    match (from, to) {
        (Some(from), Some(to)) if from != to => {
            let (from, to) = (unit::of(tx, from)?, unit::of(tx, to)?);
            mcalc::unit::convert(quantity, &from, &to, Dec::from_raw(1)?, Round::HalfUp)
        }
        _ => Ok(quantity),
    }
}

/// The dialog starts with everything that is left, on a day that a refund can have: today, unless its period is closed.
pub(super) fn start(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Vals> {
    let [id] = ids else {
        return Ok(Vals::new());
    };
    tx.sudo(|tx| {
        let kind = Kind::of(tx, *id)?;
        if !kind.is_document() {
            return Ok(Vals::new());
        }
        let mut rows = Vec::new();
        for (item, left) in offer(tx, *id, kind)? {
            rows.push(Cmd::Create(vals! {
                "id" => item,
                "item" => tx.text(LINE, item, "what")?,
                "left" => left,
                "quantity" => left,
            }));
        }
        let company = company_of(tx, *id)?;
        let mut date = settings::open_day(tx, company, tx.today())?;
        for name in ["invoice_date", "date"] {
            date = date.max(tx.date(MODEL, *id, name)?.unwrap_or(date));
        }
        Ok(vals! { "rows" => rows, "date" => date })
    })
}

fn offer(tx: &mut Tx, id: i64, kind: Kind) -> Res<Vec<(i64, Dec)>> {
    if kind.is_refund() {
        return Err(refuse(
            "환불은 다시 환불하지 않습니다. 초안으로 되돌리거나 새 송장을 만들어 주십시오.",
        ));
    }
    let left = refundable(tx, id)?;
    if left.is_empty() {
        let name = tx.text(MODEL, id, "name")?;
        return Err(Error::Invalid(format!(
            "{name}은(는) 이미 모두 환불했습니다. 초안인 환불도 셈에 넣습니다."
        )));
    }
    Ok(left)
}

/// A draft with the items as the other kind of document, which says on which side they are. `rows` are the answers of
/// the dialog. Without them it is everything that is left.
pub(super) fn make(tx: &mut Tx, id: i64, date: Date, rows: Option<&[&Vals]>) -> Res<i64> {
    let kind = Kind::of(tx, id)?;
    let left = offer(tx, id, kind)?;
    let wanted: BTreeMap<i64, Dec> = match rows {
        Some(rows) => chosen(tx, &left, rows)?,
        None => left.into_iter().collect(),
    };
    let vals = vals! {
        "kind" => kind.reversed().code(),
        "journal_id" => tx.link(MODEL, id, "journal_id")?,
        "currency_id" => tx.link(MODEL, id, "currency_id")?,
        "invoice_date" => date,
        "date" => date,
        "term_id" => Value::Null,
        "due" => date,
        "reversed_id" => id,
        "origin" => tx.text(MODEL, id, "name")?,
    };
    let refund = tx.carry_on(MODEL, id, vals)?;
    link_items(tx, id, refund, &wanted)?;
    Ok(refund)
}

fn chosen(tx: &mut Tx, left: &[(i64, Dec)], rows: &[&Vals]) -> Res<BTreeMap<i64, Dec>> {
    let mut wanted = BTreeMap::new();
    for row in rows {
        let item = row.int("id")?;
        let quantity = row.dec("quantity").unwrap_or(Dec::ZERO);
        if quantity.is_zero() {
            continue;
        }
        let known = left.iter().find(|(own, _)| *own == item);
        let most = known.map_or(Dec::ZERO, |(_, left)| *left);
        if !limits::is_within(quantity, most) {
            return Err(limits::too_many(tx, item, most)?);
        }
        wanted.insert(item, quantity);
    }
    if wanted.is_empty() {
        return Err(refuse("'환불할 수량'을 하나 이상 적어 주십시오."));
    }
    Ok(wanted)
}

/// The copies stand in the order of their originals. Headings and notes only make sense if all of it comes back.
fn link_items(tx: &mut Tx, id: i64, refund: i64, wanted: &BTreeMap<i64, Dec>) -> Res<()> {
    let originals = tx.links(MODEL, id, "item_ids")?;
    let copies = tx.links(MODEL, refund, "item_ids")?;
    if originals.len() != copies.len() {
        return Err(Error::Bug(format!("entry #{refund} lacks items")));
    }
    let mut is_whole = true;
    let mut texts = Vec::new();
    let mut unwanted = Vec::new();
    for (original, copy) in originals.into_iter().zip(copies) {
        if tx.text(LINE, original, "kind")? != "item" {
            texts.push(copy);
            continue;
        }
        let all = tx.dec(LINE, original, "quantity")?;
        let Some(quantity) = wanted.get(&original).copied() else {
            is_whole = is_whole && all.is_zero();
            unwanted.push(copy);
            continue;
        };
        tx.set(LINE, copy, "refund_of", original)?;
        if quantity != all {
            is_whole = false;
            tx.set(LINE, copy, "quantity", quantity)?;
        }
    }
    if !is_whole {
        unwanted.extend(texts);
    }
    tx.delete(LINE, &unwanted)
}

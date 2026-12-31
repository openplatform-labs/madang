//! Where a bill says something else than the order. It is told and not forbidden: the vendor may be right.

use super::LINK;
use crate::line::{self, exact};
use app_account::entry::{self, Kind, LINE};
use app_base::{product, unit};
use mbase::{Dec, Res};
use mkernel::*;

pub(super) const READS: &[&str] = &[
    line::MODEL,
    unit::MODEL,
    product::MODEL,
    product::TEMPLATE,
    "item_ids.kind",
    "item_ids.item_of",
];

pub(super) fn gaps(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut told = Vec::new();
        if Kind::of(tx, *id)? == Kind::PurchaseBill {
            for item in tx.links(entry::MODEL, *id, "item_ids")? {
                if let Some(line) = tx.link(LINE, item, LINK)? {
                    told.extend(of_item(tx, item, line)?);
                }
            }
        }
        tx.assign(entry::MODEL, *id, "purchase_gaps", told.join("\n"))?;
    }
    Ok(())
}

fn of_item(tx: &mut Tx, item: i64, line: i64) -> Res<Option<String>> {
    if line::is_by_amount(tx, line)? {
        return of_amount(tx, line);
    }
    let (Some(from), Some(to)) = (
        tx.link(LINE, item, "unit_id")?,
        tx.link(line::MODEL, line, "unit_id")?,
    ) else {
        return Ok(None);
    };
    let mut parts = Vec::new();
    let billed = net(
        tx.dec(LINE, item, "unit_price")?,
        tx.dec(LINE, item, "discount")?,
    )?;
    let billed = unit::convert_price(tx, billed, from, to)?.round_digits(4)?;
    let ordered = net(
        tx.dec(line::MODEL, line, "unit_price")?,
        tx.dec(line::MODEL, line, "discount")?,
    )?
    .round_digits(4)?;
    let unit = tx.text(unit::MODEL, to, "name")?;
    // A price for another unit is rounded.
    if billed.sub(ordered)?.abs()? > Dec::from_raw(100)? {
        parts.push(format!("단가 {} → {}", ordered.shown(), billed.shown()));
        // Nothing would be left to bill, though the vendor may only want a part of the money now.
        if billed < ordered && tx.text(line::MODEL, line, "product_id.type")? != "goods" {
            parts.push(
                "나누어 청구받는 것이면 발주 품목의 '청구 기준'을 '금액으로' 바꾸십시오"
                    .to_string(),
            );
        }
    }
    let all = tx.dec(line::MODEL, line, "billed")?;
    let (most, word) = match tx.text(line::MODEL, line, "basis")?.as_str() {
        "ordered" => (tx.dec(line::MODEL, line, "quantity")?, "주문한"),
        _ => (tx.dec(line::MODEL, line, "received")?, "받은"),
    };
    if all > most && !same_quantity(tx, line, all, most)? {
        parts.push(format!(
            "청구 수량이 {word} 것보다 많음: {} → {} {unit}",
            most.shown(),
            all.shown()
        ));
    }
    if parts.is_empty() {
        return Ok(None);
    }
    let name = line::what(tx, line)?;
    Ok(Some(format!("{name}: {}", parts.join(", "))))
}

/// A part of the amount is no difference, only more than all of it.
fn of_amount(tx: &mut Tx, line: i64) -> Res<Option<String>> {
    let open = tx.dec(line::MODEL, line, "open_amount")?;
    if !open.is_negative() {
        return Ok(None);
    }
    let billed = tx.dec(line::MODEL, line, "billed_amount")?;
    let name = line::what(tx, line)?;
    Ok(Some(format!(
        "{name}: 청구 금액이 주문한 것보다 많음: {} → {}",
        billed.add(open)?.shown(),
        billed.shown()
    )))
}

fn net(price: Dec, discount: Dec) -> Res<Dec> {
    let kept = Dec::from(100).sub(discount)?;
    price.mul_div(kept, Dec::from(100))
}

/// Whether both mean the same number of pieces.
fn same_quantity(tx: &mut Tx, line: i64, first: Dec, second: Dec) -> Res<bool> {
    let (Some(unit), Some(own)) = (
        tx.link(line::MODEL, line, "unit_id")?,
        tx.link(line::MODEL, line, "product_id.unit_id")?,
    ) else {
        return Ok(true);
    };
    let gap = exact(tx, first.sub(second)?.abs()?, unit, own)?;
    Ok(gap < unit::step(tx, own)?)
}

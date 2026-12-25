//! What a refund may come to when it is posted.

use super::{quantity_of, taken};
use crate::entry::kind::Kind;
use crate::entry::{LINE, MODEL};
use crate::refuse;
use app_base::currency;
use mbase::{Dec, Error, Res};
use mcalc::money;
use mkernel::*;

/// Refuses to give back more than the invoice, and makes up for the rounding of refunds in parts.
pub(in crate::entry) fn prepare(tx: &mut Tx, id: i64, kind: Kind) -> Res<()> {
    let invoice = tx.link(MODEL, id, "reversed_id")?;
    let invoice = invoice.filter(|_| kind.is_refund());
    if let Some(invoice) = invoice {
        check_head(tx, id, invoice)?;
    }
    let mut is_plain = true;
    for item in tx.links(MODEL, id, "item_ids")? {
        if tx.text(LINE, item, "kind")? != "item" {
            continue;
        }
        let Some(original) = tx.link(LINE, item, "refund_of")? else {
            is_plain = false;
            continue;
        };
        for name in ["unit_id", "unit_price", "discount", "tax_ids"] {
            is_plain = is_plain && tx.get(LINE, item, name)? == tx.get(LINE, original, name)?;
        }
        check_item(tx, id, original)?;
    }
    match invoice {
        Some(invoice) => check_total(tx, id, invoice, is_plain),
        None => Ok(()),
    }
}

fn check_total(tx: &mut Tx, id: i64, invoice: i64, is_plain: bool) -> Res<()> {
    if is_plain {
        make_up(tx, id, invoice)?;
    }
    let left = left_of(tx, invoice)?;
    if tx.dec(MODEL, id, "total")? > left {
        let name = tx.text(MODEL, invoice, "name")?;
        return Err(Error::Invalid(format!(
            "{name}에서 환불할 수 있는 금액은 {}까지입니다. 초안에서 줄이나 금액을 고쳐 주십시오.",
            left.grouped(money::digits(left))
        )));
    }
    Ok(())
}

fn check_head(tx: &mut Tx, id: i64, invoice: i64) -> Res<()> {
    let name = tx.text(MODEL, invoice, "name")?;
    if tx.text(MODEL, invoice, "state")? != "posted" {
        return Err(not_posted(&name));
    }
    for (field, label) in [("commercial_id", "거래처"), ("currency_id", "통화")] {
        if tx.link(MODEL, id, field)? != tx.link(MODEL, invoice, field)? {
            return Err(Error::Invalid(format!(
                "'{label}'은(는) 원래 문서 {name}과(와) 같아야 합니다."
            )));
        }
    }
    Ok(())
}

fn not_posted(name: &str) -> Error {
    Error::Invalid(format!(
        "원래 문서 {name}이(가) 전기되어 있지 않아 환불할 수 없습니다."
    ))
}

/// Whether it lies between nothing and `most`, which is below zero for what was taken off on the invoice.
pub(super) fn is_within(value: Dec, most: Dec) -> bool {
    if most.is_negative() {
        most <= value && !value.is_positive()
    } else {
        value <= most && !value.is_negative()
    }
}

pub(super) fn too_many(tx: &mut Tx, item: i64, left: Dec) -> Res<Error> {
    let what = tx.text(LINE, item, "what")?;
    Ok(Error::Invalid(if left.is_zero() {
        format!("'{what}'은(는) 이미 모두 환불했습니다.")
    } else {
        format!("'{what}'은(는) {}까지 환불할 수 있습니다.", left.shown())
    }))
}

/// Looks at one item of the invoice, with what this refund and those that are posted take back of it.
fn check_item(tx: &mut Tx, id: i64, original: i64) -> Res<()> {
    if tx.text(LINE, original, "state")? != "posted" {
        return Err(not_posted(&tx.text(LINE, original, "item_of.name")?));
    }
    let all = tx.dec(LINE, original, "quantity")?;
    let worth = tx.dec(LINE, original, "untaxed")?;
    let (mut before, mut now) = (Dec::ZERO, Dec::ZERO);
    let (mut paid_before, mut paid_now) = (Dec::ZERO, Dec::ZERO);
    let mut count = 0i64;
    for back in tx.links(LINE, original, "refund_item_ids")? {
        let is_own = tx.link(LINE, back, "item_of")? == Some(id);
        if !is_own && tx.text(LINE, back, "state")? != "posted" {
            continue;
        }
        count = count.saturating_add(1);
        let quantity = quantity_of(tx, back, original)?;
        let untaxed = taken(tx, back, "untaxed")?;
        if is_own {
            now = now.add(quantity)?;
            paid_now = paid_now.add(untaxed)?;
        } else {
            before = before.add(quantity)?;
            paid_before = paid_before.add(untaxed)?;
        }
    }
    // Each part was rounded for itself, quantities to four digits.
    let slack = Dec::from_raw(100)?.mul(Dec::from_int(count)?)?;
    let sum = before.add(now)?;
    if !is_within(sum, all) && !is_within(sum.abs()?.sub(slack)?, all.abs()?) {
        let left = all.sub(before)?.round_digits(4)?;
        return Err(too_many(tx, original, left)?);
    }
    let slack = step_of(tx, id)?.mul(Dec::from_int(count)?)?;
    let sum = paid_before.add(paid_now)?;
    if !is_within(sum, worth) && !is_within(sum.abs()?.sub(slack)?, worth.abs()?) {
        let what = tx.text(LINE, original, "what")?;
        let left = worth.sub(paid_before)?;
        return Err(Error::Invalid(format!(
            "'{what}'은(는) 공급가액 {}까지 환불할 수 있습니다.",
            left.grouped(money::digits(left))
        )));
    }
    Ok(())
}

fn step_of(tx: &mut Tx, id: i64) -> Res<Dec> {
    let currency = tx.link(MODEL, id, "currency_id")?;
    let currency = currency.ok_or_else(|| refuse("'통화'를 정해 주십시오."))?;
    currency::step(tx, currency)
}

/// What the posted refunds have left of the total.
fn left_of(tx: &mut Tx, invoice: i64) -> Res<Dec> {
    let mut left = tx.dec(MODEL, invoice, "total")?;
    let posted = field("reversed_id")
        .eq(invoice)
        .and(field("state").eq("posted"));
    let own = tx.search(MODEL, posted)?;
    for refund in &own {
        left = left.sub(tx.dec(MODEL, *refund, "total")?)?;
    }
    // Refunds of several invoices take only some items back.
    let others = field("refund_of.item_of")
        .eq(invoice)
        .and(field("state").eq("posted"));
    for back in tx.search(LINE, others)? {
        let entry = tx.link(LINE, back, "item_of")?;
        if entry.is_some_and(|entry| !own.contains(&entry)) {
            left = left.sub(taken(tx, back, "total")?)?;
        }
    }
    Ok(left)
}

/// The last part takes what is left to the last won, and none takes more than that.
fn make_up(tx: &mut Tx, id: i64, invoice: i64) -> Res<()> {
    let gap = left_of(tx, invoice)?.sub(tx.dec(MODEL, id, "total")?)?;
    if gap.is_zero() || (gap.is_positive() && !is_last(tx, id, invoice)?) {
        return Ok(());
    }
    let refunds = field("refund_of.item_of")
        .eq(invoice)
        .and(field("kind").eq("item"));
    let parts = tx.count(LINE, refunds)?.saturating_add(1);
    let parts = Dec::from_int(i64::try_from(parts).unwrap_or(i64::MAX))?;
    if gap.abs()? > step_of(tx, id)?.mul(parts)?.mul(Dec::from(2))? {
        return Ok(());
    }
    // It belongs to what is refunded, not to what is usual today.
    let mut account = None;
    for item in tx.links(MODEL, id, "item_ids")? {
        account = tx.link(LINE, item, "account_id")?.or(account);
    }
    let vals = vals! {
        "item_of" => id,
        "sequence" => 100_000,
        "name" => "끝수 조정",
        "account_id" => account,
        "unit_price" => gap,
        "tax_ids" => Vec::<i64>::new(),
    };
    tx.create(LINE, vals)?;
    Ok(())
}

fn is_last(tx: &mut Tx, id: i64, invoice: i64) -> Res<bool> {
    for item in tx.links(MODEL, invoice, "item_ids")? {
        let mut left = tx.dec(LINE, item, "quantity")?;
        for back in tx.links(LINE, item, "refund_item_ids")? {
            let is_own = tx.link(LINE, back, "item_of")? == Some(id);
            if is_own || tx.text(LINE, back, "state")? == "posted" {
                left = left.sub(quantity_of(tx, back, item)?)?;
            }
        }
        let is_open = !left.round_digits(4)?.is_zero();
        if is_open && tx.text(LINE, item, "kind")? == "item" {
            return Ok(false);
        }
    }
    Ok(true)
}

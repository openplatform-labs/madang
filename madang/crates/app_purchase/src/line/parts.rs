//! Lines that the vendor bills by an amount, as work that is paid in parts. What is written on the bill as the quantity
//! says nothing there: only what it comes to counts.

use super::progress::{is_live, signed};
use super::{MODEL, amounts, is_goods};
use crate::order::guards::check_line;
use crate::refuse;
use app_account::entry::LINE;
use app_base::currency;
use mbase::{Dec, Error, Res};
use mcalc::tax::{Line, counts_pieces, part_of, price_of};
use mkernel::*;

pub(crate) const BY_AMOUNT: &str = "amount";

pub(crate) fn is_by_amount(tx: &mut Tx, id: i64) -> Res<bool> {
    Ok(tx.text(MODEL, id, "basis")? == BY_AMOUNT)
}

/// The smallest amount in the currency of the record.
fn step(tx: &mut Tx, model: &str, id: i64) -> Res<Dec> {
    match tx.link(model, id, "currency_id")? {
        Some(currency) => currency::step(tx, currency),
        None => Dec::from_raw(1),
    }
}

/// The part of a line that has this price before taxes.
pub(crate) fn share(tx: &mut Tx, id: i64, amount: Dec) -> Res<Line> {
    let step = step(tx, MODEL, id)?;
    if amount.round_step(step, mbase::Round::HalfUp)? != amount {
        let what = super::what(tx, id)?;
        return Err(Error::Invalid(format!(
            "'{what}'의 금액은 {} 단위로 적어 주십시오.",
            step.shown()
        )));
    }
    let line = amounts::asked(tx, id)?;
    part_of(&line, amount, step)
}

/// What an item of a bill comes to before taxes, as `billed` tells its quantity.
pub(crate) fn said(tx: &mut Tx, item: i64) -> Res<Dec> {
    if !is_live(tx, item)? {
        return Ok(Dec::ZERO);
    }
    let amount = price(tx, LINE, item)?;
    signed(tx, item, amount)
}

/// What the record says before taxes: a line of an order or an item of a bill.
pub(super) fn price(tx: &mut Tx, model: &str, id: i64) -> Res<Dec> {
    let line = Line {
        unit_price: tx.dec(model, id, "unit_price")?,
        quantity: tx.dec(model, id, "quantity")?,
        discount: tx.dec(model, id, "discount")?,
        taxes: Vec::new(),
    };
    let step = step(tx, model, id)?;
    price_of(&line, step)
}

pub(super) fn fill(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let (mut billed, mut open) = (Dec::ZERO, Dec::ZERO);
        if is_by_amount(tx, *id)? {
            for item in tx.links(MODEL, *id, "bill_item_ids")? {
                billed = billed.add(said(tx, item)?)?;
            }
            if tx.text(MODEL, *id, "state")? == "confirmed" {
                open = price(tx, MODEL, *id)?.sub(billed)?;
            }
        }
        tx.assign(MODEL, *id, "billed_amount", billed)?;
        tx.assign(MODEL, *id, "open_amount", open)?;
    }
    Ok(())
}

pub(super) fn keep_refunds_below(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.dec(MODEL, *id, "billed_amount")?.is_negative() {
            return Err(super::progress::too_much_back(tx, *id)?);
        }
    }
    Ok(())
}

/// Goods are settled with what came, piece by piece.
pub(super) fn check_basis(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.link(MODEL, *id, "product_id")?.is_none() {
            continue;
        }
        let is_goods = is_goods(tx, *id)?;
        match tx.text(MODEL, *id, "basis")?.as_str() {
            BY_AMOUNT if is_goods => {
                return Err(refuse(
                    "물품은 금액으로 나누어 청구받을 수 없습니다. '청구 기준'을 받은 만큼이나 주문한 만큼으로 하십시오.",
                ));
            }
            BY_AMOUNT if counts_pieces(&amounts::asked(tx, *id)?.taxes) => {
                return Err(refuse(
                    "개수마다 붙는 세금이 있는 품목은 금액으로 나누어 청구받을 수 없습니다.",
                ));
            }
            "received" if !is_goods => {
                return Err(refuse(
                    "서비스는 입고가 없습니다. '청구 기준'을 주문한 만큼이나 금액으로 하십시오.",
                ));
            }
            _ => {}
        }
    }
    Ok(())
}

/// Bills over parts of an amount would count as the whole quantity.
pub(super) fn keep_basis(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        check_line(tx, *id)?;
        if is_by_amount(tx, *id)? || is_goods(tx, *id)? {
            continue;
        }
        for item in tx.links(MODEL, *id, "bill_item_ids")? {
            if is_live(tx, item)? {
                return Err(refuse(
                    "이미 청구서가 있는 품목은 금액으로 청구받는 것을 그만둘 수 없습니다. 청구서를 먼저 취소하십시오.",
                ));
            }
        }
    }
    Ok(())
}

/// An amount only means the same in the same currency.
pub(crate) fn check_currency(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let Some(line) = tx.link(LINE, *id, crate::bill::LINK)? else {
            continue;
        };
        if is_by_amount(tx, line)?
            && tx.link(MODEL, line, "currency_id")? != tx.link(LINE, *id, "currency_id")?
        {
            return Err(refuse(
                "금액으로 청구받는 발주의 청구서는 '통화'가 발주와 같아야 합니다.",
            ));
        }
    }
    Ok(())
}

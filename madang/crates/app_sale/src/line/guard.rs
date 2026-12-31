//! What must not change about a line any more, and what follows from a change of an order that runs already.

use super::{ITEM, MODEL, is_by_amount, price};
use crate::{delivery, order, refuse};
use app_account::entry;
use app_base::{limit, unit};
use app_stock::moves;
use mbase::{Dec, Error, Res, Round};
use mkernel::*;

/// What a line comes to, for the customer and for us.
const SUMS: &[&str] = &["untaxed", "total", "book_untaxed", "margin", "book_margin"];

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .constraint(
            &[
                "kind",
                "product_id",
                "name",
                "quantity",
                "discount",
                "served",
            ],
            check,
        )
        .constraint(
            &[
                "quantity",
                "unit_id",
                "unit_price",
                "untaxed",
                "total",
                "book_untaxed",
                "margin",
                "book_margin",
            ],
            check_size,
        )
        .onchange(&["unit_price", "discount"], price::typed_in_form)
        .on_create(added)
        .on_change(&["kind", "order_id"], keep_place)
        .on_change(&["quantity", "unit_id"], check_step)
        .on_change(
            &[
                "product_id",
                "option_ids",
                "quantity",
                "unit_id",
                "unit_price",
                "discount",
                "tax_ids",
            ],
            check_order,
        )
        .on_change(&["unit_price", "discount"], keep_typed)
        .on_change(&["product_id", "unit_id", "tax_ids"], keep_invoiced)
        .on_change(&["unit_price", "discount"], keep_invoiced_price)
        .on_change(&["product_id"], check_used)
        .on_change(&["product_id", "unit_id"], keep_sent)
        .on_change(&["product_id", "quantity", "unit_id"], deliver)
        .on_delete(removed)
        .done()
}

fn check(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let has_product = tx.link(MODEL, *id, "product_id")?.is_some();
        if tx.text(MODEL, *id, "kind")? != ITEM {
            if has_product {
                return Err(refuse("제목과 메모에는 상품이 없습니다."));
            }
            if tx.text(MODEL, *id, "name")?.trim().is_empty() {
                return Err(refuse("제목과 메모에는 '설명'을 적으십시오."));
            }
            continue;
        }
        if !has_product {
            return Err(refuse("품목마다 '상품'을 고르십시오."));
        }
        if tx.dec(MODEL, *id, "quantity")?.is_negative() {
            return Err(refuse(
                "'수량'은 0 이상입니다. 돌려받는 것은 출고에서 반품으로 하십시오.",
            ));
        }
        let discount = tx.dec(MODEL, *id, "discount")?;
        if discount.is_negative() || discount > Dec::from(100) {
            return Err(refuse("'할인(%)'은 0부터 100까지입니다."));
        }
        let served = tx.dec(MODEL, *id, "served")?;
        if served.is_negative() || served > tx.dec(MODEL, *id, "quantity")? {
            return Err(refuse("마친 수량은 0부터 주문한 수량까지입니다."));
        }
    }
    Ok(())
}

fn check_size(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let typed = [("quantity", "수량"), ("unit_price", "단가")];
    for id in ids {
        limit::check(tx, MODEL, *id, &typed)?;
        limit::check_sums(tx, MODEL, *id, SUMS)?;
        // Boxes of a million are added up as pieces.
        let units = tx.link(MODEL, *id, "unit_id")?;
        if let Some((own, stocked)) = units.zip(tx.link(MODEL, *id, "product_id.unit_id")?) {
            let quantity = tx.dec(MODEL, *id, "quantity")?;
            let pieces = unit::convert(tx, quantity, own, stocked, Round::HalfUp)?;
            if limit::is_large(pieces)? {
                return Err(refuse(
                    "'수량'이 상품 단위로 너무 큽니다. 1,000,000,000,000(1조)보다 작게 적어 주십시오.",
                ));
            }
        }
    }
    Ok(())
}

/// Nobody can send half a piece. Only if a part of a box has gone, an order may end with it.
fn check_step(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let quantity = tx.dec(MODEL, *id, "quantity")?;
        let Some(own) = tx.link(MODEL, *id, "unit_id")? else {
            continue;
        };
        let step = unit::step(tx, own)?;
        let rest = quantity.sub(tx.dec(MODEL, *id, "delivered")?)?;
        if quantity.round_step(step, Round::HalfUp)? != quantity && !rest.is_zero() {
            let unit = tx.label(unit::MODEL, own)?;
            return Err(Error::Invalid(format!(
                "'수량' {}은(는) {} {unit} 단위로 적어 주십시오.",
                quantity.shown(),
                step.shown()
            )));
        }
    }
    Ok(())
}

fn added(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let order = order_of(tx, *id)?;
        order::check_open(tx, order)?;
        if tx.text(MODEL, *id, "kind")? != ITEM {
            continue;
        }
        if is_running(tx, order)? || price::is_own(tx, *id)? {
            price::fix(tx, *id)?;
        }
    }
    check_used(tx, ids)?;
    check_step(tx, ids)?;
    deliver(tx, ids)
}

/// A quotation is asked when it is confirmed.
fn check_used(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let order = order_of(tx, *id)?;
        if tx.link(MODEL, *id, "product_id")?.is_some()
            && !tx.flag(MODEL, *id, "product_id.active")?
            && is_running(tx, order)?
        {
            let what = tx.text(MODEL, *id, "product_id.full_name")?;
            return Err(Error::Invalid(format!(
                "보관한 상품입니다: {what}. 다른 상품으로 바꾸거나 상품 목록에서 되살린 뒤에 더하십시오."
            )));
        }
    }
    Ok(())
}

fn keep_place(_: &mut Tx, _: &[i64]) -> Res<()> {
    Err(refuse(
        "줄의 종류와 주문은 바꿀 수 없습니다. 지우고 새로 더하십시오.",
    ))
}

fn check_order(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let order = order_of(tx, *id)?;
        order::check_open(tx, order)?;
    }
    Ok(())
}

/// Also for prices that didn't come from a form.
fn keep_typed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        price::typed(tx, *id)?;
    }
    Ok(())
}

/// A contract over an amount may grow or shrink while it is invoiced.
fn keep_invoiced_price(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let mut counted = Vec::new();
    for id in ids {
        if !is_by_amount(tx, *id)? {
            counted.push(*id);
        }
    }
    keep_invoiced(tx, &counted)
}

/// The invoices of an order come to its total only if the price is the same on all of them.
fn keep_invoiced(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let live = field("sale_line_id")
        .is_in(ids.to_vec())
        .and(field("state").ne("cancelled"));
    if let Some(item) = tx.find(entry::LINE, live)? {
        let what = tx.text(entry::LINE, item, "sale_line_id.product_id.full_name")?;
        return Err(Error::Invalid(format!(
            "'{what}'은(는) 이미 송장에 있어 상품, 단위, 가격, 세금을 바꿀 수 없습니다. 송장을 먼저 취소하십시오."
        )));
    }
    Ok(())
}

/// Another product or unit is fine as long as nothing has gone out. What is planned is planned anew.
fn keep_sent(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let gone = field(delivery::LINE).eq(*id).and(field("state").eq("done"));
        if let Some(gone) = tx.find(moves::MODEL, gone)? {
            let what = tx.text(moves::MODEL, gone, "product_id.full_name")?;
            return Err(Error::Invalid(format!(
                "'{what}'은(는) 이미 나갔으므로 상품과 단위를 바꿀 수 없습니다."
            )));
        }
    }
    delivery::cancel_open(tx, ids)
}

/// Plans what a line of a running order wants now.
fn deliver(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let mut lines = Vec::new();
    for id in ids {
        let order = order_of(tx, *id)?;
        if tx.text(MODEL, *id, "kind")? != ITEM || !is_running(tx, order)? {
            continue;
        }
        let quantity = tx.dec(MODEL, *id, "quantity")?;
        let delivered = tx.dec(MODEL, *id, "delivered")?;
        if quantity < delivered {
            let what = tx.text(MODEL, *id, "product_id.full_name")?;
            return Err(Error::Invalid(format!(
                "'{what}'은(는) 이미 {}을(를) 보냈습니다. 그보다 줄이려면 먼저 반품을 받으십시오.",
                delivered.shown()
            )));
        }
        lines.push(*id);
    }
    delivery::cover(tx, &lines)
}

/// An agreed line is taken back by its quantity, so that its history stays. What has a delivery or an invoice can't go
/// anyway, since these point to it.
fn removed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let order = order_of(tx, *id)?;
        let is_item = tx.text(MODEL, *id, "kind")? == ITEM;
        if is_item && is_running(tx, order)? {
            return Err(refuse(
                "확정한 주문의 품목은 지울 수 없습니다. 수량을 0으로 줄이십시오.",
            ));
        }
        if tx.flag(order::MODEL, order, "is_locked")? {
            order::check_open(tx, order)?;
        }
    }
    Ok(())
}

fn is_running(tx: &mut Tx, order: i64) -> Res<bool> {
    Ok(tx.text(order::MODEL, order, "state")? == order::CONFIRMED)
}

fn order_of(tx: &mut Tx, id: i64) -> Res<i64> {
    crate::must(tx.link(MODEL, id, "order_id")?, "주문")
}

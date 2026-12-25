//! What must not change about an order any more.

use super::{CANCELLED, CONFIRMED, DRAFT, MODEL};
use crate::{delivery, line, refuse};
use app_base::{limit, partner};
use app_stock::transfer;
use mbase::{Error, Res};
use mkernel::*;

/// What an order comes to, for the customer and for us.
const SUMS: &[&str] = &["untaxed", "total", "book_untaxed", "margin", "book_margin"];

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .on_change(&["company_id"], keep_company)
        .on_change(
            &[
                "partner_id",
                "pricelist_id",
                "warehouse_id",
                "delivery_partner_id",
                "currency_id",
            ],
            keep_terms,
        )
        .on_change(&["date"], keep_date)
        .constraint(&["confirmed_on", "agreed_on"], check_agreed)
        .constraint(SUMS, check_size)
        .on_change(&["ship_date"], move_deliveries)
        .on_delete(keep_used)
        .done()
}

pub(super) fn check_dates(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let date = tx.date(MODEL, *id, "date")?;
        let until = tx.date(MODEL, *id, "valid_until")?;
        if let (Some(date), Some(until)) = (date, until)
            && until < date
        {
            return Err(refuse("'유효 기한'은 견적일보다 빠를 수 없습니다."));
        }
    }
    Ok(())
}

/// Its number, its warehouse, its accounts and its taxes all belong to the company.
fn keep_company(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if !tx.is_new(MODEL, *id)? {
            return Err(refuse(
                "주문의 '회사'는 바꿀 수 없습니다. 그 회사에서 새로 만드십시오.",
            ));
        }
    }
    Ok(())
}

/// What the customer has agreed to, and where the goods are already on their way.
fn keep_terms(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let state = tx.text(MODEL, *id, "state")?;
        if (state == CONFIRMED || state == CANCELLED) && !tx.is_new(MODEL, *id)? {
            return Err(refuse(
                "확정했거나 취소한 주문의 고객, 가격표, 창고, 배송지는 바꿀 수 없습니다.",
            ));
        }
    }
    Ok(())
}

fn keep_date(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let state = tx.text(MODEL, *id, "state")?;
        if (state == CONFIRMED || state == CANCELLED) && !tx.is_new(MODEL, *id)? {
            return Err(refuse(
                "확정했거나 취소한 주문의 '견적일'은 바꿀 수 없습니다. 고치려면 취소하고 '다시 작성'을 누르십시오.",
            ));
        }
    }
    Ok(())
}

fn check_size(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        limit::check_sums(tx, MODEL, *id, SUMS)?;
    }
    Ok(())
}

/// Reports count an order on the day when it was confirmed.
fn check_agreed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let agreed = tx.date(MODEL, *id, "agreed_on")?;
        if agreed.is_some() && agreed != tx.date(MODEL, *id, "confirmed_on")? {
            return Err(refuse(
                "확정한 주문의 '주문일'은 바꿀 수 없습니다. 고치려면 취소하고 '다시 작성'을 누르십시오.",
            ));
        }
    }
    Ok(())
}

/// The warehouse works by the dates of the deliveries.
fn move_deliveries(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let Some(date) = tx.date(MODEL, *id, "ship_date")? else {
            continue;
        };
        if tx.text(MODEL, *id, "state")? != CONFIRMED {
            continue;
        }
        let open = field(delivery::ORDER)
            .eq(*id)
            .and(field("return_of_id").is_empty())
            .and(field("state").is_in(delivery::UNFINISHED));
        let open = tx.search(transfer::MODEL, open)?;
        tx.write(transfer::MODEL, &open, vals! { "date" => date })?;
    }
    Ok(())
}

fn keep_used(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let state = tx.text(MODEL, *id, "state")?;
        let name = tx.text(MODEL, *id, "name")?;
        if state != DRAFT && state != CANCELLED {
            return Err(Error::Invalid(format!(
                "{name}은(는) 지울 수 없습니다. 먼저 취소하십시오."
            )));
        }
    }
    Ok(())
}

/// Whether the lines of the order can still be changed. A cancelled one is history, a locked one is agreed.
pub(crate) fn check_open(tx: &mut Tx, order: i64) -> Res<()> {
    if tx.text(MODEL, order, "state")? == CANCELLED {
        return Err(refuse(
            "취소한 주문의 품목은 바꿀 수 없습니다. 먼저 '다시 작성'을 누르십시오.",
        ));
    }
    if tx.flag(MODEL, order, "is_locked")? {
        return Err(refuse(
            "잠근 주문의 품목은 바꿀 수 없습니다. 먼저 잠금을 푸십시오.",
        ));
    }
    Ok(())
}

/// Nobody agrees on something new with a customer or about goods that are put away.
pub(super) fn check_used(tx: &mut Tx, order: i64) -> Res<()> {
    for path in ["partner_id", "commercial_id"] {
        if let Some(customer) = tx.link(MODEL, order, path)?
            && !tx.sudo(|tx| tx.flag(partner::MODEL, customer, "active"))?
        {
            let name = tx.link_label(MODEL, order, path)?;
            return Err(Error::Invalid(format!(
                "보관한 고객입니다: {name}. 다른 고객으로 바꾸거나 거래처 목록에서 되살린 뒤에 확정하십시오."
            )));
        }
    }
    let mut gone = Vec::new();
    for id in super::items(tx, order)? {
        if tx.link(line::MODEL, id, "product_id")?.is_some()
            && !tx.flag(line::MODEL, id, "product_id.active")?
        {
            gone.push(tx.text(line::MODEL, id, "product_id.full_name")?);
        }
    }
    if gone.is_empty() {
        return Ok(());
    }
    Err(Error::Invalid(format!(
        "보관한 상품입니다: {}. 다른 상품으로 바꾸거나 상품 목록에서 되살린 뒤에 확정하십시오.",
        gone.join(", ")
    )))
}

/// The first line that says something: a product or a word.
pub(super) fn check_lines(tx: &mut Tx, order: i64) -> Res<()> {
    let items = super::items(tx, order)?;
    let mut has_quantity = false;
    for id in items {
        has_quantity |= tx.dec(line::MODEL, id, "quantity")?.is_positive();
    }
    if !has_quantity {
        return Err(refuse("품목을 하나 이상 적으십시오."));
    }
    if tx.dec(MODEL, order, "total")?.is_negative() {
        return Err(refuse("합계가 0보다 작은 견적은 확정할 수 없습니다."));
    }
    Ok(())
}

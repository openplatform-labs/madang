//! What must not be changed any more, and what has to follow a change.

use super::{EDITABLE, MODEL, is_confirmed, lines_of};
use crate::{bill, company, line, must, receipt, refuse};
use app_base::{limit, partner};
use app_stock::moves;
use mbase::{Error, Res};
use mkernel::*;

pub(super) fn check_due(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let due = tx.date(MODEL, *id, "due")?;
        if due.is_some() && due < tx.date(MODEL, *id, "date")? {
            return Err(refuse("'납기'는 요청일보다 빠를 수 없습니다."));
        }
    }
    Ok(())
}

pub(super) fn keep_terms(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let state = tx.text(MODEL, *id, "state")?;
        // An action that makes an order and confirms it at once is not a change.
        if !EDITABLE.contains(&state.as_str()) && !tx.is_new(MODEL, *id)? {
            return Err(refuse(
                "발주한 뒤에는 공급처, 창고, 통화를 바꿀 수 없습니다. 취소하고 새로 만드십시오.",
            ));
        }
    }
    Ok(())
}

/// What an order comes to, for the vendor and for us.
pub(super) const SUMS: &[&str] = &["untaxed", "total", "book_untaxed", "book_total"];

pub(super) fn keep_date(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let state = tx.text(MODEL, *id, "state")?;
        if !EDITABLE.contains(&state.as_str()) && !tx.is_new(MODEL, *id)? {
            return Err(refuse(
                "발주한 뒤에는 '요청일'을 바꿀 수 없습니다. 취소하고 새로 만드십시오.",
            ));
        }
    }
    Ok(())
}

pub(super) fn check_size(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        limit::check_sums(tx, MODEL, *id, SUMS)?;
    }
    Ok(())
}

/// The rate of this day has decided what the order comes to.
pub(super) fn check_agreed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let agreed = tx.date(MODEL, *id, "agreed_on")?;
        if agreed.is_some() && agreed != tx.date(MODEL, *id, "ordered_date")? {
            return Err(refuse(
                "발주한 뒤에는 '발주일'을 바꿀 수 없습니다. 취소하고 새로 만드십시오.",
            ));
        }
    }
    Ok(())
}

/// Nobody orders something new from a vendor or of goods that are put away.
pub(super) fn check_used(tx: &mut Tx, order: i64) -> Res<()> {
    let vendor = must(tx.link(MODEL, order, "partner_id")?, "공급처")?;
    if !tx.flag(partner::MODEL, vendor, "active")? {
        let name = tx.link_label(MODEL, order, "partner_id")?;
        return Err(Error::Invalid(format!(
            "보관한 공급처입니다: {name}. 다른 공급처로 바꾸거나 거래처 목록에서 되살린 뒤에 발주하십시오."
        )));
    }
    let mut gone = Vec::new();
    for line in lines_of(tx, order)? {
        if tx.link(line::MODEL, line, "product_id")?.is_some()
            && !tx.flag(line::MODEL, line, "product_id.active")?
        {
            gone.push(tx.text(line::MODEL, line, "product_id.full_name")?);
        }
    }
    if gone.is_empty() {
        return Ok(());
    }
    Err(Error::Invalid(format!(
        "보관한 상품입니다: {}. 다른 상품으로 바꾸거나 상품 목록에서 되살린 뒤에 발주하십시오.",
        gone.join(", ")
    )))
}

/// The vendor comes earlier or later than agreed, and the warehouse has to know.
pub(super) fn follow_due(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if is_confirmed(tx, *id)? {
            receipt::reschedule(tx, *id)?;
        }
    }
    Ok(())
}

pub(super) fn keep_confirmed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let state = tx.text(MODEL, *id, "state")?;
        if !matches!(state.as_str(), "draft" | "cancelled") {
            return Err(refuse(
                "작성 중이거나 취소한 발주만 지울 수 있습니다. 먼저 취소하십시오.",
            ));
        }
        let lines = lines_of(tx, *id)?;
        let moves = field("purchase_line_id").is_in(lines.clone());
        if tx.count(moves::MODEL, moves)? > 0 || bill::count_of(tx, &lines)? > 0 {
            return Err(refuse(
                "입고나 청구서가 있던 발주는 지울 수 없습니다. 취소한 채로 두십시오.",
            ));
        }
    }
    Ok(())
}

/// A bigger order than the one that was approved needs a manager.
pub(crate) fn check_limit(tx: &mut Tx, order: i64) -> Res<()> {
    let total = tx.dec(MODEL, order, "book_total")?;
    if total <= tx.dec(MODEL, order, "approved_total")? {
        return Ok(());
    }
    let company = must(tx.link(MODEL, order, "company_id")?, "회사")?;
    if company::may_order(tx, company, total)? {
        return tx.set(MODEL, order, "approved_total", total);
    }
    Err(refuse(
        "승인받은 금액보다 커져서 구매 관리자만 바꿀 수 있습니다. 새 발주를 만들거나 관리자에게 맡기십시오.",
    ))
}

/// Whether the order of this line was given. If it can't be changed at all, this fails.
pub(crate) fn check_line(tx: &mut Tx, id: i64) -> Res<bool> {
    let Some(order) = tx.link(line::MODEL, id, "order_id")? else {
        return Ok(false);
    };
    match tx.text(MODEL, order, "state")?.as_str() {
        "confirmed" => Ok(true),
        "draft" | "sent" => Ok(false),
        // An action that writes an order and asks for its approval at once.
        "to_approve" if tx.is_new(line::MODEL, id)? && tx.is_new(MODEL, order)? => Ok(false),
        _ => Err(refuse(
            "승인을 기다리거나 취소한 발주의 품목은 바꿀 수 없습니다.",
        )),
    }
}

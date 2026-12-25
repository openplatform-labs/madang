//! What a line may say, and what changes with it once it is ordered.

use super::MODEL;
use crate::order::guards::{check_limit, check_line};
use crate::{receipt, refuse};
use app_base::{limit, unit};
use mbase::{Dec, Error, Res};
use mkernel::*;
use std::collections::BTreeMap;

pub(super) fn check_product(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(MODEL, *id, "kind")? != "item" {
            continue;
        }
        if tx.link(MODEL, *id, "product_id")?.is_none() {
            return Err(refuse("'상품'을 고르십시오."));
        }
        let own = tx.link(MODEL, *id, "product_id.unit_id")?;
        let Some((unit, own)) = tx.link(MODEL, *id, "unit_id")?.zip(own) else {
            return Err(refuse("'단위'를 고르십시오."));
        };
        if !unit::is_same_kind(tx, unit, own)? {
            return Err(refuse("'단위'는 상품 단위로 바꿀 수 있는 것이어야 합니다."));
        }
    }
    Ok(())
}

pub(super) fn check_numbers(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.dec(MODEL, *id, "quantity")?.is_negative() {
            return Err(refuse(
                "'수량'은 0보다 작을 수 없습니다. 돌려보내려면 입고를 반품하십시오.",
            ));
        }
        if tx.dec(MODEL, *id, "unit_price")?.is_negative() {
            return Err(refuse("'단가'는 0보다 작을 수 없습니다."));
        }
        let discount = tx.dec(MODEL, *id, "discount")?;
        if discount.is_negative() || discount > Dec::from(100) {
            return Err(refuse("'할인(%)'은 0에서 100 사이입니다."));
        }
    }
    Ok(())
}

pub(super) fn check_size(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let typed = [
        ("quantity", "수량"),
        ("needed", "수량"),
        ("unit_price", "단가"),
    ];
    for id in ids {
        limit::check(tx, MODEL, *id, &typed)?;
        limit::check_sums(tx, MODEL, *id, &["untaxed", "total", "book_untaxed"])?;
    }
    Ok(())
}

/// The lines of orders that were given, by order. Fails if one of them can't be changed any more.
fn given(tx: &mut Tx, ids: &[i64]) -> Res<BTreeMap<i64, Vec<i64>>> {
    let mut orders: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    for id in ids {
        if !check_line(tx, *id)? {
            continue;
        }
        if let Some(order) = tx.link(MODEL, *id, "order_id")? {
            orders.entry(order).or_default().push(*id);
        }
    }
    Ok(orders)
}

/// Receipts, bills and the approval belong to the order that the line was given with.
pub(super) fn keep_order(_tx: &mut Tx, _ids: &[i64]) -> Res<()> {
    Err(refuse(
        "품목을 다른 발주로 옮길 수 없습니다. 지우고 새로 더하십시오.",
    ))
}

pub(super) fn added(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    follow_quantity(tx, ids)
}

pub(super) fn follow_quantity(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for (order, lines) in given(tx, ids)? {
        check_limit(tx, order)?;
        receipt::cover(tx, order, &lines)?;
    }
    Ok(())
}

/// What is already here keeps its value. The bill settles the difference.
pub(super) fn follow_price(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for (order, lines) in given(tx, ids)? {
        check_limit(tx, order)?;
        receipt::reprice(tx, &lines)?;
    }
    Ok(())
}

pub(super) fn keep_product(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if check_line(tx, *id)? && !tx.is_new(MODEL, *id)? {
            let name = super::what(tx, *id)?;
            return Err(Error::Invalid(format!(
                "발주한 품목({name})의 상품과 단위는 바꿀 수 없습니다. 수량을 0으로 하고 새 줄을 더하십시오."
            )));
        }
    }
    Ok(())
}

pub(super) fn keep_ordered(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let state = tx.text(MODEL, *id, "state")?;
        if matches!(state.as_str(), "to_approve" | "confirmed") {
            return Err(refuse(
                "발주한 품목은 지울 수 없습니다. 더 받지 않으려면 수량을 줄이십시오.",
            ));
        }
    }
    Ok(())
}

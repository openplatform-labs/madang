//! Charges a down payment.

use super::make::write;
use super::share::{Share, deposit_row, slack};
use crate::{deposit, order, refuse};
use app_account::tax;
use mbase::{Dec, Error, Res, Round};
use mcalc::tax::{Line, Rounding, Tax, compute, split};
use mkernel::*;
use std::collections::BTreeMap;

/// The most that can still be charged in advance: what no invoice has yet.
pub fn most(tx: &mut Tx, order: i64) -> Res<Dec> {
    let invoiced = tx.dec(order::MODEL, order, "invoiced_total")?;
    Ok(order::goal(tx, order)?.sub(invoiced)?.max(Dec::ZERO))
}

/// Makes the draft of an invoice over `amount`, taxes and all, as a part of the whole order. `name` says what it is,
/// such as "선급금 30%". Lines with different taxes have their share each. Runs without the rights of the user, who must
/// be allowed to change the order.
pub fn charge(tx: &mut Tx, order: i64, amount: Dec, name: &str) -> Res<i64> {
    crate::work(tx, |tx| {
        let Some((_, step)) = order::rounding(tx, order)? else {
            return Err(refuse("주문의 '통화'를 정해 주십시오."));
        };
        if tx.text(order::MODEL, order, "state")? != order::CONFIRMED {
            return Err(refuse("확정한 주문에만 선급금을 청구할 수 있습니다."));
        }
        if tx.flag(order::MODEL, order, "is_closed")? {
            return Err(refuse("청구를 마감한 주문입니다. 마감을 먼저 푸십시오."));
        }
        let most = most(tx, order)?;
        if !amount.is_positive() || amount > most {
            return Err(Error::Invalid(format!(
                "선급금은 0보다 크고, 아직 청구하지 않은 {}까지입니다.",
                most.shown()
            )));
        }
        let mut rows = Vec::new();
        for (taxes, total) in parts(tx, order, amount, step)? {
            let vals = vals! {
                "order_id" => order,
                "name" => name,
                "tax_ids" => taxes.clone(),
                "total" => total,
            };
            let deposit = tx.create(deposit::MODEL, vals)?;
            rows.push(deposit_row(tx, order, deposit, &taxes, total, name)?);
        }
        let slack = slack(tx, order, rows.len())?;
        write(
            tx,
            vec![Share {
                order,
                rows,
                target: amount,
                slack,
            }],
        )
    })
}

/// The amount shared out to each set of taxes that the order has. A tax for each piece belongs to the goods and comes
/// with their invoice.
fn parts(tx: &mut Tx, order: i64, amount: Dec, step: Dec) -> Res<Vec<(Vec<i64>, Dec)>> {
    let Some((lines, document)) = order::document(tx, order)? else {
        return Ok(Vec::new());
    };
    let lines: Vec<Line> = lines.into_iter().map(|line| line.calc).collect();
    let mut parts: BTreeMap<Vec<i64>, Dec> = BTreeMap::new();
    for part in split(&lines, &document, amount, step)? {
        let mut taxes = Vec::new();
        for own in part.taxes {
            if tx.text(tax::MODEL, own.id, "kind")? != "fixed" {
                taxes.push(own.id);
            }
        }
        let sum = parts.entry(taxes).or_insert(Dec::ZERO);
        *sum = sum.add(part.amounts.total)?;
    }
    // A discount with other taxes than the goods would have a down payment below zero. The largest part bears it.
    let mut rest = Dec::ZERO;
    for total in parts.values() {
        rest = rest.add(total.min(&Dec::ZERO).to_owned())?;
    }
    let mut parts: Vec<(Vec<i64>, Dec)> = parts
        .into_iter()
        .filter(|(_, total)| total.is_positive())
        .collect();
    if let Some((_, largest)) = parts.iter_mut().max_by_key(|(_, total)| *total) {
        *largest = largest.add(rest)?;
    }
    Ok(parts)
}

/// The price that comes to `total` together with its taxes, or as close to it as the smallest step allows.
pub(super) fn price_for(total: Dec, taxes: &[Tax], rounding: Rounding, step: Dec) -> Res<Dec> {
    let sample = Dec::from(1_000_000);
    let fine = Dec::from_raw(1)?;
    let whole = total_of(sample, taxes, rounding, fine)?;
    if !whole.is_positive() {
        return Err(refuse("이 세금으로는 선급금을 셈할 수 없습니다."));
    }
    let usual = total
        .mul_div(sample, whole)?
        .round_step(step, Round::HalfUp)?;
    for price in [usual, usual.sub(step)?, usual.add(step)?] {
        if total_of(price, taxes, rounding, step)? == total {
            return Ok(price);
        }
    }
    Ok(usual)
}

fn total_of(unit_price: Dec, taxes: &[Tax], rounding: Rounding, step: Dec) -> Res<Dec> {
    let line = Line {
        unit_price,
        quantity: Dec::ONE,
        discount: Dec::ZERO,
        taxes: taxes.to_vec(),
    };
    Ok(compute(&[line], rounding, step)?.total)
}

//! What the lines come to. Taxes may be rounded for the whole order, so one line can't be computed without the others.

use super::{MODEL, is_by_amount, share};
use crate::{must, order};
use app_account::{settings, tax};
use app_base::{currency, product, unit};
use mbase::{Dec, Res};
use mcalc::tax::{Document, Line, Rounding, compute};
use mkernel::*;
use std::collections::BTreeSet;

pub(super) const DEPENDS: &[&str] = &[
    "kind",
    "order_id.currency_id",
    "order_id.company_id.account_settings_ids.tax_rounding",
    "order_id.line_ids.kind",
    "order_id.line_ids.sequence",
    "order_id.line_ids.quantity",
    "order_id.line_ids.unit_price",
    "order_id.line_ids.discount",
    "order_id.line_ids.tax_ids.kind",
    "order_id.line_ids.tax_ids.amount",
    "order_id.line_ids.tax_ids.price_included",
    "order_id.line_ids.tax_ids.affects_next",
    "order_id.line_ids.tax_ids.affected",
    "order_id.line_ids.tax_ids.sequence",
    "order_id.line_ids.tax_ids.member_ids.amount",
    "order_id.line_ids.tax_ids.member_ids.sequence",
];

pub(super) fn asked(tx: &mut Tx, id: i64) -> Res<Line> {
    let taxes = tx.links(MODEL, id, "tax_ids")?;
    Ok(Line {
        unit_price: tx.dec(MODEL, id, "unit_price")?,
        quantity: tx.dec(MODEL, id, "quantity")?,
        discount: tx.dec(MODEL, id, "discount")?,
        taxes: tax::engine(tx, &taxes)?,
    })
}

pub(super) fn of_lines(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let mut orders = BTreeSet::new();
    for id in ids {
        let order = tx.link(MODEL, *id, "order_id")?;
        match order {
            Some(order) if tx.text(MODEL, *id, "kind")? == "item" => {
                orders.insert(order);
            }
            _ => assign(tx, *id, [Dec::ZERO; 3])?,
        }
    }
    for order in orders {
        let items = order::lines_of(tx, order)?;
        let mut lines = Vec::new();
        for item in &items {
            lines.push(asked(tx, *item)?);
        }
        let Some(sums) = sums(tx, order, &lines)? else {
            continue;
        };
        for (item, amounts) in items.iter().zip(&sums.lines) {
            if ids.contains(item) {
                assign(tx, *item, [amounts.untaxed, amounts.tax, amounts.total])?;
            }
        }
    }
    Ok(())
}

fn sums(tx: &mut Tx, order: i64, lines: &[Line]) -> Res<Option<Document>> {
    let company = tx.link(order::MODEL, order, "company_id")?;
    let currency = tx.link(order::MODEL, order, "currency_id")?;
    let (Some(company), Some(currency)) = (company, currency) else {
        return Ok(None);
    };
    let step = currency::step(tx, currency)?;
    let rounding = settings::rounding(tx, company)?;
    compute(lines, rounding, step).map(Some)
}

/// What `still_to_bill` needs, from the order.
pub(crate) const TO_BILL: &[&str] = &[
    "currency_id",
    "company_id.account_settings_ids.tax_rounding",
    "line_ids.currency_id",
    "line_ids.kind",
    "line_ids.sequence",
    "line_ids.to_bill",
    "line_ids.basis",
    "line_ids.open_amount",
    "line_ids.unit_price",
    "line_ids.discount",
    "line_ids.quantity",
    "line_ids.tax_ids.kind",
    "line_ids.tax_ids.amount",
    "line_ids.tax_ids.price_included",
    "line_ids.tax_ids.affects_next",
    "line_ids.tax_ids.affected",
    "line_ids.tax_ids.sequence",
    "line_ids.tax_ids.member_ids.amount",
    "line_ids.tax_ids.member_ids.sequence",
];

/// What a bill for all that is due now comes to, with tax.
pub(crate) fn still_to_bill(tx: &mut Tx, order: i64) -> Res<Dec> {
    let mut lines = Vec::new();
    for item in order::lines_of(tx, order)? {
        if is_by_amount(tx, item)? {
            let open = tx.dec(MODEL, item, "open_amount")?;
            if !open.is_zero() {
                lines.push(share(tx, item, open)?);
            }
            continue;
        }
        let quantity = tx.dec(MODEL, item, "to_bill")?;
        if !quantity.is_zero() {
            lines.push(Line {
                quantity,
                ..asked(tx, item)?
            });
        }
    }
    let sums = sums(tx, order, &lines)?;
    Ok(sums.map_or(Dec::ZERO, |sums| sums.total))
}

fn assign(tx: &mut Tx, id: i64, amounts: [Dec; 3]) -> Res<()> {
    for (name, amount) in ["untaxed", "tax", "total"].iter().zip(amounts) {
        tx.assign(MODEL, id, name, amount)?;
    }
    Ok(())
}

pub(super) fn in_books(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut amount = tx.dec(MODEL, *id, "untaxed")?;
        if tx.link(MODEL, *id, "order_id")?.is_some() {
            amount = amount.mul(tx.dec(MODEL, *id, "order_id.rate")?)?;
        }
        tx.assign(MODEL, *id, "book_untaxed", amount)?;
    }
    Ok(())
}

/// One unit of the line without tax, as exact as numbers are here, told for the unit in which the product is counted.
pub(super) fn net_price(tx: &mut Tx, id: i64) -> Res<Dec> {
    tx.sudo(|tx| {
        let mut line = asked(tx, id)?;
        line.quantity = Dec::ONE;
        let sums = compute(&[line], Rounding::PerLine, Dec::from_raw(1)?)?;
        let net = sums.lines.first().map_or(Dec::ZERO, |line| line.untaxed);
        let product = must(tx.link(MODEL, id, "product_id")?, "상품")?;
        let own = must(tx.link(product::MODEL, product, "unit_id")?, "단위")?;
        let unit = must(tx.link(MODEL, id, "unit_id")?, "단위")?;
        unit::convert_price(tx, net, unit, own)
    })
}

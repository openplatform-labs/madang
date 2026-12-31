//! What one order puts on an invoice, and what that must come to. Taxes and prices are rounded anew on every invoice,
//! so parts of an order can come to a little more or less than the whole. Whatever is made here comes to exactly the
//! difference between what is invoiced and what the invoiced quantities are worth together; a line "끝수 조정" makes up
//! for the rest.

use super::advance::price_for;
use super::drafts::{open_deposits, quantities};
use super::entries::ACCOUNT;
use super::make::{Bill, Deposits};
use crate::{deposit, line, order, refuse};
use app_account::{entry, invoice, settings, tax};
use app_base::product;
use mbase::{Dec, Res};
use mcalc::money;
use mcalc::tax::Line;
use mkernel::*;
use std::collections::BTreeMap;

/// A row of the invoice, with what is needed to compute it if it has an amount.
#[derive(Debug, Clone)]
pub(super) struct Row {
    pub vals: Vals,
    pub calc: Option<Line>,
}

#[derive(Debug, Clone)]
pub(super) struct Share {
    pub order: i64,
    pub rows: Vec<Row>,
    /// What the rows must come to.
    pub target: Dec,
    /// How far they can be off by rounding alone. More than that is the work of somebody who has changed an invoice by
    /// hand, and stays.
    pub slack: Dec,
}

pub(super) fn of(tx: &mut Tx, bill: &Bill) -> Res<Share> {
    let order = bill.order;
    let (now, after) = quantities(tx, order, &bill.wants)?;
    let value = order::value_of(tx, order, &after)?;
    let gained = value.sub(order::value_of(tx, order, &now)?)?;
    let goal = order::goal(tx, order)?;
    let mut rows = lines(tx, bill)?;

    let deposits = open_deposits(tx, order)?;
    let mut open = Dec::ZERO;
    for (_, amount) in &deposits {
        open = open.add(amount.max(&Dec::ZERO).to_owned())?;
    }
    let mut less = super::deduction(value, open, goal)?;
    let mut fair = BTreeMap::new();
    match bill.deposits {
        Deposits::AtLast => {}
        Deposits::AtOnce => less = less.max(gained.min(open)).max(Dec::ZERO),
        Deposits::InStep => {
            fair = in_step(tx, order, &deposits, value, goal)?;
            let mut sum = Dec::ZERO;
            for part in fair.values() {
                sum = sum.add(*part)?;
            }
            less = less.max(sum.min(gained)).max(Dec::ZERO);
        }
    }
    // First the fair part of each, and then whatever more has to be.
    let mut parts = BTreeMap::new();
    for (id, amount) in &deposits {
        let part = fair.get(id).copied().unwrap_or(Dec::ZERO);
        let part = part.min(less).min(*amount).max(Dec::ZERO);
        less = less.sub(part)?;
        parts.insert(*id, part);
    }
    let mut kept = Dec::ZERO;
    for (id, amount) in deposits {
        let fair = parts.get(&id).copied().unwrap_or(Dec::ZERO);
        let part = if amount.is_negative() {
            amount
        } else {
            amount.min(fair.add(less)?)
        };
        if part.is_positive() {
            less = less.sub(part.sub(fair)?)?;
        }
        kept = kept.add(amount.sub(part)?)?;
        if !part.is_zero() {
            rows.push(deduct(tx, order, id, part)?);
        }
    }
    let invoiced = tx.dec(order::MODEL, order, "invoiced_total")?;
    let target = value.add(kept)?.sub(invoiced)?;
    let slack = slack(tx, order, rows.len())?;
    Ok(Share {
        order,
        rows,
        target,
        slack,
    })
}

/// How much is to be taken off each open down payment so that as much of it is gone as `value` is of the `goal`.
fn in_step(
    tx: &mut Tx,
    order: i64,
    deposits: &[(i64, Dec)],
    value: Dec,
    goal: Dec,
) -> Res<BTreeMap<i64, Dec>> {
    let step = order::rounding(tx, order)?.map_or(Dec::ONE, |(_, step)| step);
    let mut found = BTreeMap::new();
    if !goal.is_positive() {
        return Ok(found);
    }
    for (id, open) in deposits {
        let charged = tx.dec(deposit::MODEL, *id, "charged")?;
        let deducted = tx.dec(deposit::MODEL, *id, "deducted")?;
        let gone = money::round(charged.mul_div(value.min(goal), goal)?, step)?;
        found.insert(*id, gone.sub(deducted)?.max(Dec::ZERO).min(*open));
    }
    Ok(found)
}

/// The lines with a quantity, each heading that has such lines below it, and the notes that follow them.
fn lines(tx: &mut Tx, bill: &Bill) -> Res<Vec<Row>> {
    let mut rows = Vec::new();
    let mut heading = None;
    let mut is_billed = false;
    let priced = order::priced(tx, bill.order)?;
    let step = order::rounding(tx, bill.order)?.map_or(Dec::ONE, |(_, step)| step);
    for id in tx.links(order::MODEL, bill.order, "line_ids")? {
        let kind = tx.text(line::MODEL, id, "kind")?;
        let text = vals! {
            "kind" => kind.as_str(),
            "name" => line::wording(tx, id)?,
            "sale_order_id" => bill.order,
        };
        if kind != line::ITEM {
            let row = Row {
                vals: text,
                calc: None,
            };
            if kind == "section" {
                heading = Some(row);
                is_billed = false;
            } else if is_billed {
                rows.push(row);
            }
            continue;
        }
        let quantity = bill.wants.iter().find(|(own, _)| *own == id);
        let quantity = quantity.map_or(Dec::ZERO, |(_, quantity)| *quantity);
        let own = priced.iter().find(|line| line.id == id);
        is_billed = !quantity.is_zero();
        let Some(own) = own.filter(|_| is_billed) else {
            continue;
        };
        rows.extend(heading.take());
        let vals = text
            .set("sale_line_id", id)
            .set("product_id", tx.link(line::MODEL, id, "product_id")?)
            .set("unit_id", tx.link(line::MODEL, id, "unit_id")?)
            .set("tax_ids", tx.links(line::MODEL, id, "tax_ids")?);
        for (source, quantity) in sources(tx, id, quantity)? {
            rows.push(Row {
                vals: vals.clone().set("refund_of", source),
                calc: Some(own.part(tx, quantity, step)?),
            });
        }
    }
    Ok(rows)
}

/// The invoice items that a quantity is for. Only what goes back has any.
fn sources(tx: &mut Tx, id: i64, quantity: Dec) -> Res<Vec<(Option<i64>, Dec)>> {
    // A part of an amount is none of the quantity of an item.
    if !quantity.is_negative() || line::is_by_amount(tx, id)? {
        return Ok(vec![(None, quantity)]);
    }
    let unit = tx.link(line::MODEL, id, "unit_id")?;
    let mut parts = Vec::new();
    for (source, part) in invoice::sources(tx, super::entries::LINE, id, quantity.neg()?, unit)? {
        parts.push((source, part.neg()?));
    }
    Ok(parts)
}

/// The row that takes `part` of a down payment off, or charges it again if it is less than nothing.
fn deduct(tx: &mut Tx, order: i64, id: i64, part: Dec) -> Res<Row> {
    let taxes = tx.links(deposit::MODEL, id, "tax_ids")?;
    let name = tx.text(deposit::MODEL, id, "name")?;
    deposit_row(tx, order, id, &taxes, part.neg()?, &format!("{name} 빼기"))
}

/// `effect` is what the row does to the down payment: more than nothing if it charges some.
pub(super) fn deposit_row(
    tx: &mut Tx,
    order: i64,
    id: i64,
    taxes: &[i64],
    effect: Dec,
    name: &str,
) -> Res<Row> {
    let Some((rounding, step)) = order::rounding(tx, order)? else {
        return Err(refuse("주문의 '통화'를 정해 주십시오."));
    };
    let company = crate::must(tx.link(order::MODEL, order, "company_id")?, "회사")?;
    let engine = tax::engine(tx, taxes)?;
    let unit_price = price_for(effect.abs()?, &engine, rounding, step)?;
    let quantity = if effect.is_negative() {
        Dec::ONE.neg()?
    } else {
        Dec::ONE
    };
    let mut vals = vals! {
        "kind" => "item",
        "name" => name,
        "sale_order_id" => order,
        "sale_deposit_id" => id,
        "sale_deposit_amount" => effect,
        "is_deduction" => effect.is_negative(),
        "tax_ids" => taxes.to_vec(),
    };
    let settings = settings::of(tx, company)?;
    if let Some(account) = tx.link(settings::MODEL, settings, ACCOUNT)? {
        vals.put("account_id", account);
    }
    Ok(Row {
        vals,
        calc: Some(Line {
            unit_price,
            quantity,
            discount: Dec::ZERO,
            taxes: engine,
        }),
    })
}

/// Half a step for each amount and tax of each item, and a little more for the sharing out.
pub(crate) fn slack(tx: &mut Tx, order: i64, more: usize) -> Res<Dec> {
    let step = order::rounding(tx, order)?.map_or(Dec::ZERO, |(_, step)| step);
    let items = tx.count(entry::LINE, field("sale_order_id").eq(order))?;
    let items = items.saturating_add(more).saturating_add(1);
    let items = i64::try_from(items).unwrap_or(i64::MAX);
    step.mul(Dec::from_int(items.saturating_mul(3))?)
}

/// What a line is called where its text is empty.
pub(crate) fn title(tx: &mut Tx, id: i64) -> Res<String> {
    match tx.link(line::MODEL, id, "product_id")? {
        Some(product) => tx.text(product::MODEL, product, "full_name"),
        None => tx.text(line::MODEL, id, "name"),
    }
}

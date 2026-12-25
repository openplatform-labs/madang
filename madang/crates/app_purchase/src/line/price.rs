//! What a line starts with: the unit, the price and the taxes that go with the vendor and the product.

use super::MODEL;
use crate::{must, order};
use app_account::tax;
use app_base::{currency, partner, product, unit, vendor};
use mbase::{Dec, Res};
use mkernel::*;

/// What this vendor asks for the product, the smallest quantity first.
fn offers(tx: &mut Tx, id: i64, product: i64) -> Res<Vec<i64>> {
    let Some(partner) = tx.link(MODEL, id, "order_id.partner_id")? else {
        return Ok(Vec::new());
    };
    let top = tx.link(partner::MODEL, partner, "commercial_id")?;
    let template = tx.link(product::MODEL, product, "template_id")?;
    let own = field("partner_id.commercial_id")
        .eq(top)
        .and(field("template_id").eq(template))
        .and(
            field("product_id")
                .is_empty()
                .or(field("product_id").eq(product)),
        );
    tx.page(
        vendor::MODEL,
        &Query::new(own).order("min_quantity, sequence, id"),
    )
}

/// What the vendor calls the product. Its own name stands beside it already, so it isn't said again.
pub(super) fn name(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let Some(product) = tx.link(MODEL, *id, "product_id")? else {
            continue;
        };
        let mut name = String::new();
        if let Some(offer) = offers(tx, *id, product)?.first() {
            let code = tx.text(vendor::MODEL, *offer, "vendor_code")?;
            if !code.is_empty() {
                name = format!("공급처 코드 {code}");
            }
        }
        tx.assign(MODEL, *id, "name", name)?;
    }
    Ok(())
}

/// The name of a line in a message.
pub(crate) fn what(tx: &mut Tx, id: i64) -> Res<String> {
    let product = tx.text(MODEL, id, "product_id.full_name")?;
    if product.is_empty() {
        return tx.text(MODEL, id, "name");
    }
    Ok(product)
}

pub(super) fn label(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut label = tx.text(MODEL, *id, "order_id.name")?;
        let name = what(tx, *id)?;
        if !label.is_empty() && !name.is_empty() {
            label.push_str(" · ");
        }
        label.push_str(&name);
        tx.assign(MODEL, *id, "label", label)?;
    }
    Ok(())
}

/// The unit in which the vendor sells, or else that of the product.
pub(super) fn usual_unit(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut unit = None;
        if let Some(product) = tx.link(MODEL, *id, "product_id")? {
            if let Some(offer) = offers(tx, *id, product)?.first() {
                unit = tx.link(vendor::MODEL, *offer, "unit_id")?;
            }
            if unit.is_none() {
                unit = tx.link(product::MODEL, product, "unit_id")?;
            }
        }
        tx.assign(MODEL, *id, "unit_id", unit)?;
    }
    Ok(())
}

/// The price of the vendor for this quantity. Below the least that it sells, it is the price for that; without any, it
/// is what the product costs us. An order that was given keeps its prices.
pub(super) fn ask_vendor(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let has_order = tx.link(MODEL, *id, "order_id")?.is_some();
        let state = if has_order {
            tx.text(MODEL, *id, "order_id.state")?
        } else {
            String::new()
        };
        if !order::EDITABLE.contains(&state.as_str()) && !tx.is_new(MODEL, *id)? {
            continue;
        }
        let Some(product) = tx.link(MODEL, *id, "product_id")? else {
            continue;
        };
        let company = tx.link(MODEL, *id, "order_id.company_id")?;
        let found = tx.in_company(company, |tx| ask(tx, *id, product))?;
        let Some((price, discount, days)) = found else {
            continue;
        };
        tx.assign(MODEL, *id, "list_price", price)?;
        tx.assign(MODEL, *id, "list_discount", discount)?;
        tx.assign(MODEL, *id, "delay_days", days)?;
    }
    Ok(())
}

fn ask(tx: &mut Tx, id: i64, product: i64) -> Res<Option<(Dec, Dec, i64)>> {
    let (Some(partner), Some(unit), Some(currency)) = (
        tx.link(MODEL, id, "order_id.partner_id")?,
        tx.link(MODEL, id, "unit_id")?,
        tx.link(MODEL, id, "order_id.currency_id")?,
    ) else {
        return Ok(None);
    };
    let date = tx.date(MODEL, id, "order_id.date")?.unwrap_or(tx.today());
    let mut want = vendor::Want {
        vendor: Some(partner),
        product,
        quantity: tx.dec(MODEL, id, "quantity")?,
        unit,
        date,
    };
    let mut found = vendor::choose(tx, &want)?;
    if found.is_none()
        && let Some(offer) = offers(tx, id, product)?.first()
    {
        want.quantity = tx.dec(vendor::MODEL, *offer, "min_quantity")?;
        want.unit = tx.link(vendor::MODEL, *offer, "unit_id")?.unwrap_or(unit);
        found = vendor::choose(tx, &want)?;
        if let Some(price) = &mut found {
            price.price = unit::convert_price(tx, price.price, want.unit, unit)?;
        }
    }
    let (price, from, discount, days) = match found {
        Some(price) => (
            price.price,
            price.currency,
            price.discount,
            price.delay_days,
        ),
        None => {
            let own = must(tx.link(product::MODEL, product, "unit_id")?, "단위")?;
            let cost = tx.dec(product::MODEL, product, "cost")?;
            let cost = unit::convert_price(tx, cost, own, unit)?;
            (cost, currency::of_company(tx)?, Dec::ZERO, 0)
        }
    };
    let price = in_currency(tx, price, from, currency, date)?;
    Ok(Some((price, discount, days)))
}

/// Prices aren't rounded to the currency, only amounts are.
fn in_currency(tx: &mut Tx, price: Dec, from: i64, to: i64, date: mbase::Date) -> Res<Dec> {
    if from == to {
        return price.round_digits(4);
    }
    let (from, to) = (
        currency::rate(tx, from, date)?,
        currency::rate(tx, to, date)?,
    );
    let in_books = price.mul_div(from.value, from.units)?;
    in_books.mul_div(to.units, to.value)?.round_digits(4)
}

/// Takes over what the vendor asks when that has changed. Until then, what somebody typed stays.
pub(super) fn terms(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let Some(product) = tx.link(MODEL, *id, "product_id")? else {
            continue;
        };
        let price = tx.dec(MODEL, *id, "list_price")?;
        let discount = tx.dec(MODEL, *id, "list_discount")?;
        let asked = format!("{product}: {price}, {discount}%");
        if tx.text(MODEL, *id, "taken_terms")? != asked {
            tx.assign(MODEL, *id, "unit_price", price)?;
            tx.assign(MODEL, *id, "discount", discount)?;
            tx.assign(MODEL, *id, "taken_terms", asked)?;
        }
    }
    Ok(())
}

pub(super) fn usual_taxes(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut taxes = Vec::new();
        if tx.text(MODEL, *id, "kind")? == "item"
            && tx.link(MODEL, *id, "order_id")?.is_some()
            && let Some(company) = tx.link(MODEL, *id, "order_id.company_id")?
        {
            let product = tx.link(MODEL, *id, "product_id")?;
            let partner = tx.link(MODEL, *id, "order_id.partner_id")?;
            taxes = tax::usual(tx, "purchase", company, product, partner)?;
        }
        tx.assign(MODEL, *id, "tax_ids", taxes)?;
    }
    Ok(())
}

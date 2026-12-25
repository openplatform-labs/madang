//! The price of a line. It follows the price list until somebody types another one or the order is confirmed. From then
//! on `priced_for` holds what the price was made for, and it stays until the product or the unit changes.

use super::{ITEM, MODEL};
use crate::order;
use app_base::pricelist;
use mbase::{Dec, Res, Round};
use mkernel::*;

/// The price for one unit and the discount in percent.
struct Offer {
    price: Dec,
    discount: Dec,
}

pub(super) fn usual(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if is_fixed(tx, *id)? {
            continue;
        }
        let offer = offer(tx, *id)?;
        let (price, discount) = offer.map_or((Dec::ZERO, Dec::ZERO), |offer| {
            (offer.price, offer.discount)
        });
        tx.assign(MODEL, *id, "unit_price", price)?;
        tx.assign(MODEL, *id, "discount", discount)?;
    }
    Ok(())
}

/// Keeps the price of a line as it is now, whatever happens to the price list or the quantity.
pub fn fix(tx: &mut Tx, id: i64) -> Res<()> {
    let key = key(tx, id)?;
    if tx.text(MODEL, id, "priced_for")? != key {
        tx.set(MODEL, id, "priced_for", key)?;
    }
    Ok(())
}

/// Gives a line the price of the list again.
pub(crate) fn release(tx: &mut Tx, id: i64) -> Res<()> {
    tx.set(MODEL, id, "priced_for", "")
}

/// Whether somebody has typed another price than that of the list.
pub(super) fn is_own(tx: &mut Tx, id: i64) -> Res<bool> {
    let Some(offer) = offer(tx, id)? else {
        return Ok(false);
    };
    Ok(tx.dec(MODEL, id, "unit_price")? != offer.price
        || tx.dec(MODEL, id, "discount")? != offer.discount)
}

/// The next change of the quantity doesn't take a typed price away.
pub(super) fn typed(tx: &mut Tx, id: i64) -> Res<()> {
    if tx.link(MODEL, id, "product_id")?.is_some() && is_own(tx, id)? {
        fix(tx, id)?;
    }
    Ok(())
}

/// The same in a form, which keeps only what somebody has written. Price and discount go together, so if one of the two
/// was typed, the other one is written with it.
pub(super) fn typed_in_form(tx: &mut Tx, id: i64) -> Res<()> {
    let price = tx.dec(MODEL, id, "unit_price")?;
    let discount = tx.dec(MODEL, id, "discount")?;
    typed(tx, id)?;
    if is_fixed(tx, id)? {
        let vals = vals! { "unit_price" => price, "discount" => discount };
        tx.write(MODEL, &[id], vals)?;
    }
    Ok(())
}

fn is_fixed(tx: &mut Tx, id: i64) -> Res<bool> {
    let fixed = tx.text(MODEL, id, "priced_for")?;
    Ok(!fixed.is_empty() && fixed == key(tx, id)?)
}

fn key(tx: &mut Tx, id: i64) -> Res<String> {
    let product = tx.link(MODEL, id, "product_id")?.unwrap_or(0);
    let unit = tx.link(MODEL, id, "unit_id")?.unwrap_or(0);
    Ok(format!("{product}/{unit}"))
}

/// What the price list says today.
fn offer(tx: &mut Tx, id: i64) -> Res<Option<Offer>> {
    if tx.text(MODEL, id, "kind")? != ITEM {
        return Ok(None);
    }
    let (Some(product), Some(unit), Some(order)) = (
        tx.link(MODEL, id, "product_id")?,
        tx.link(MODEL, id, "unit_id")?,
        tx.link(MODEL, id, "order_id")?,
    ) else {
        return Ok(None);
    };
    let list = tx.link(order::MODEL, order, "pricelist_id")?;
    let company = tx.link(order::MODEL, order, "company_id")?;
    let date = tx.date(order::MODEL, order, "date")?;
    let want = pricelist::Want {
        product,
        quantity: tx.dec(MODEL, id, "quantity")?,
        unit,
        date: date.unwrap_or(tx.today()),
        options: tx.links(MODEL, id, "option_ids")?,
    };
    let found = tx.in_company(company, |tx| pricelist::price(tx, list, &want))?;
    let price = found.price.round_digits(4)?;
    // The discount is shown apart if the two together say the same as the price.
    let full = found.full_price.round_digits(4)?;
    let discount = found.discount.round_digits(2)?;
    let kept = Dec::from(100).sub(discount)?;
    let is_exact =
        discount.is_positive() && full.mul_div(kept, Dec::from(100))?.round_digits(4)? == price;
    Ok(Some(if is_exact {
        Offer {
            price: full,
            discount,
        }
    } else {
        Offer {
            price,
            discount: Dec::ZERO,
        }
    }))
}

/// What the goods of the line cost us, in the currency of the order and for one unit of the line.
pub(super) fn unit_cost(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let cost = cost_of(tx, *id)?;
        tx.assign(MODEL, *id, "unit_cost", cost)?;
    }
    Ok(())
}

fn cost_of(tx: &mut Tx, id: i64) -> Res<Dec> {
    let (Some(product_unit), Some(unit)) = (
        tx.link(MODEL, id, "product_id.unit_id")?,
        tx.link(MODEL, id, "unit_id")?,
    ) else {
        return Ok(Dec::ZERO);
    };
    let cost = tx.dec(MODEL, id, "product_id.cost")?;
    let cost = app_base::unit::convert_price(tx, cost, product_unit, unit)?;
    let own = tx.link(MODEL, id, "order_id.company_id.currency_id")?;
    let currency = tx.link(MODEL, id, "order_id.currency_id")?;
    let (Some(own), Some(currency)) = (own, currency) else {
        return Ok(Dec::ZERO);
    };
    if own == currency {
        return cost.round_digits(4);
    }
    let date = tx.date(MODEL, id, "order_id.date")?.unwrap_or(tx.today());
    let company = tx.link(MODEL, id, "order_id.company_id")?;
    let rate = tx.in_company(company, |tx| app_base::currency::rate(tx, currency, date))?;
    cost.mul_div(rate.units, rate.value)?.round_step(
        Dec::ONE.mul_div(Dec::ONE, Dec::from(10_000))?,
        Round::HalfUp,
    )
}

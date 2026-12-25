//! The price that an item starts with.

use super::items::document;
use super::*;

pub(super) fn usual_price(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let (Some(kind), Some(product), Some(unit)) = (
            document(tx, *id)?,
            tx.link(LINE, *id, "product_id")?,
            tx.link(LINE, *id, "unit_id")?,
        ) else {
            continue;
        };
        let (Some(company), Some(currency)) = (
            tx.link(LINE, *id, "item_of.company_id")?,
            tx.link(LINE, *id, "item_of.currency_id")?,
        ) else {
            continue;
        };
        let date = tx.date(LINE, *id, "item_of.invoice_date")?;
        let wanted = Wanted {
            product,
            unit,
            currency,
            quantity: tx.dec(LINE, *id, "quantity")?,
            partner: tx.link(LINE, *id, "item_of.partner_id")?,
            date: date.unwrap_or(tx.today()),
        };
        let price = tx.in_company(Some(company), |tx| match kind.is_sale() {
            true => sale_price(tx, &wanted).map(Some),
            false => purchase_price(tx, &wanted),
        })?;
        if let Some(price) = price {
            tx.assign(LINE, *id, "unit_price", price)?;
        }
    }
    Ok(())
}

struct Wanted {
    product: i64,
    unit: i64,
    currency: i64,
    quantity: Dec,
    partner: Option<i64>,
    date: Date,
}

fn sale_price(tx: &mut Tx, wanted: &Wanted) -> Res<Dec> {
    let list = match wanted.partner {
        Some(partner) => pricelist::for_partner(tx, partner)?,
        None => None,
    };
    let want = pricelist::Want {
        product: wanted.product,
        quantity: wanted.quantity,
        unit: wanted.unit,
        date: wanted.date,
        options: Vec::new(),
    };
    let price = pricelist::price(tx, list, &want)?.price;
    let from = pricelist::currency_of(tx, list)?;
    in_currency(tx, price, from, wanted)
}

fn purchase_price(tx: &mut Tx, wanted: &Wanted) -> Res<Option<Dec>> {
    let Some(partner) = wanted.partner else {
        return Ok(None);
    };
    let want = vendor::Want {
        vendor: Some(partner),
        product: wanted.product,
        quantity: wanted.quantity,
        unit: wanted.unit,
        date: wanted.date,
    };
    match vendor::choose(tx, &want)? {
        Some(found) => {
            let kept = Dec::from(100).sub(found.discount)?;
            let price = found.price.mul_div(kept, Dec::from(100))?;
            in_currency(tx, price, found.currency, wanted).map(Some)
        }
        None => Ok(None),
    }
}

/// Prices aren't rounded to the currency, only amounts are.
fn in_currency(tx: &mut Tx, price: Dec, from: i64, wanted: &Wanted) -> Res<Dec> {
    if from == wanted.currency {
        return price.round_digits(4);
    }
    let from = currency::rate(tx, from, wanted.date)?;
    let to = currency::rate(tx, wanted.currency, wanted.date)?;
    let in_books = price.mul_div(from.value, from.units)?;
    in_books.mul_div(to.units, to.value)?.round_digits(4)
}

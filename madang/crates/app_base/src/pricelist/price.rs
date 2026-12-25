use super::rule::{bases_of, read};
use super::{MODEL, RULES};
use crate::{currency, partner, product, unit};
use mbase::{Date, Dec, Res};
use mcalc::price::{self, Order, Price, Pricelist};
use mkernel::*;

/// Amounts of the company are divided by this at most, so that their six digits can hold them.
const LARGEST_SCALE: i32 = 1_000_000;

/// What somebody wants to have a price for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Want {
    pub product: i64,
    pub quantity: Dec,
    pub unit: i64,
    pub date: Date,
    /// Of `product::choices`, those that go with the order.
    pub options: Vec<i64>,
}

/// The price for one `want.unit` in the currency of the list, or in that of the company without a list. It isn't
/// rounded to the currency: only the amount of a line is.
pub fn price(tx: &mut Tx, list: Option<i64>, want: &Want) -> Res<Price> {
    tx.sudo(|tx| {
        let ids: Vec<i64> = match list {
            Some(list) => bases_of(tx, list)?.into_iter().collect(),
            None => Vec::new(),
        };
        let home = currency::of_company(tx)?;
        let mut is_foreign = false;
        for id in &ids {
            is_foreign |= tx.link(MODEL, *id, "currency_id")? != Some(home);
        }
        let scale = if is_foreign {
            scale_for(tx, want)?
        } else {
            Dec::ONE
        };
        let item = product::item(tx, want.product, &want.options, scale)?;
        let order = Order {
            quantity: want.quantity,
            unit: unit::of(tx, want.unit)?,
            date: want.date,
        };
        let mut lists = Vec::new();
        for id in ids {
            let own = tx.link(MODEL, id, "currency_id")?.unwrap_or(home);
            let rate = currency::relative(tx, own, want.date, scale)?;
            let mut rules = Vec::new();
            for rule in rules_for(tx, id, want.product, &item.categories)? {
                rules.push(read(tx, rule)?);
            }
            lists.push(Pricelist { id, rate, rules });
        }
        // Without a list the price is that of an empty one.
        let list = list.unwrap_or_else(|| {
            lists.push(Pricelist {
                id: 0,
                rate: scale,
                rules: Vec::new(),
            });
            0
        });
        price::price(&lists, list, &item, &order)
    })
}

/// The currency that `price` answers in.
pub fn currency_of(tx: &mut Tx, list: Option<i64>) -> Res<i64> {
    let home = currency::of_company(tx)?;
    match list {
        Some(list) => tx.sudo(|tx| Ok(tx.link(MODEL, list, "currency_id")?.unwrap_or(home))),
        None => Ok(home),
    }
}

/// Which list a partner buys from: its own, or else the first one for its country, or else the first one for all.
pub fn for_partner(tx: &mut Tx, id: i64) -> Res<Option<i64>> {
    tx.sudo(|tx| {
        if let Some(own) = tx.link(partner::MODEL, id, "pricelist_id")?
            && tx.flag(MODEL, own, "active")?
        {
            return Ok(Some(own));
        }
        let open = field("company_id")
            .is_empty()
            .or(field("company_id").eq(tx.company()));
        if let Some(country) = tx.link(partner::MODEL, id, "country_id")? {
            let there = open.clone().and(field("country_ids").eq(country));
            if let Some(list) = tx.find(MODEL, there)? {
                return Ok(Some(list));
            }
        }
        let anywhere = open.clone().and(field("country_ids").is_empty());
        match tx.find(MODEL, anywhere)? {
            Some(list) => Ok(Some(list)),
            None => tx.find(MODEL, open),
        }
    })
}

/// Only what may apply, since a list can have thousands of rules.
fn rules_for(tx: &mut Tx, list: i64, product: i64, categories: &[i64]) -> Res<Vec<i64>> {
    let template = tx.link(product::MODEL, product, "template_id")?;
    let any = field("scope").eq("all");
    let of_category = field("category_id").is_in(categories.to_vec());
    let of_template = field("template_id").eq(template);
    let of_product = field("product_id").eq(product);
    let target = Domain::Or(vec![any, of_category, of_template, of_product]);
    tx.search(RULES, field("pricelist_id").eq(list).and(target))
}

/// A rate such as 0.000725 dollars for a won has only three digits left. So the amounts are given in the largest unit of
/// won that divides them all, and the rate for as many won.
fn scale_for(tx: &mut Tx, want: &Want) -> Res<Dec> {
    let item = product::item(tx, want.product, &want.options, Dec::ONE)?;
    let mut scale = LARGEST_SCALE;
    while scale > 1 {
        let divisor = Dec::from(scale);
        let mut is_exact = true;
        for amount in [item.list_price, item.extra, item.cost] {
            let part = amount.mul_div(Dec::ONE, divisor)?;
            is_exact &= part.mul(divisor)? == amount;
        }
        if is_exact {
            return Ok(divisor);
        }
        scale = scale.checked_div(10).unwrap_or(1);
    }
    Ok(Dec::ONE)
}

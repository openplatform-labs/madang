//! Price lists: which rule applies, and what price it gives.

mod quote;
mod select;

use crate::unit::{Unit, ratio};
use mbase::{Date, Dec, Error, Res};
use quote::{Found, Quote};
use select::select;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pricelist {
    pub id: i64,
    /// What one unit of the company's currency costs in the list's currency.
    pub rate: Dec,
    pub rules: Vec<Rule>,
}

/// Of the rules that fit, the one for the narrowest scope applies, then for the largest minimum quantity, then for the
/// deepest category, then with the highest id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub id: i64,
    pub scope: Scope,
    /// Only for this unit, in which `min_quantity` then is. Otherwise that is in the product's unit.
    pub unit: Option<i64>,
    /// 0 for any quantity, also a returned one, which is negative.
    pub min_quantity: Dec,
    /// Both days count.
    pub start: Option<Date>,
    pub end: Option<Date>,
    pub formula: Formula,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Variant(i64),
    Product(i64),
    /// With the categories below it.
    Category(i64),
    All,
}

/// Amounts are in the list's currency and for one of the product's unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Formula {
    Fixed(Dec),
    Adjusted(Adjustment),
}

/// The base less the discount, rounded, plus the surcharge, and kept within the margins over the base.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Adjustment {
    pub base: Base,
    /// In percent. A markup is negative.
    pub discount: Dec,
    /// Rounds the price of the unit asked for to a multiple of this.
    pub round: Option<Dec>,
    pub surcharge: Dec,
    pub min_margin: Option<Dec>,
    pub max_margin: Option<Dec>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Base {
    ListPrice,
    Cost,
    Pricelist(i64),
}

/// Prices are in the company's currency and for one `unit`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub variant: i64,
    pub product: i64,
    /// The product's own category first, then each parent.
    pub categories: Vec<i64>,
    pub unit: Unit,
    /// With `extra`.
    pub list_price: Dec,
    /// What this variant costs more than the product. It goes on top of a fixed price that is not for the variant.
    pub extra: Dec,
    pub cost: Dec,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Order {
    pub quantity: Dec,
    pub unit: Unit,
    pub date: Date,
}

/// In the list's currency for one of the unit asked for, to 6 decimals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Price {
    pub price: Dec,
    /// The rule of the list itself, or `None` for the list price.
    pub rule: Option<i64>,
    /// The price before the plain discounts that led to `price`: those from the list price or another list, without any
    /// other adjustment. Without such a discount it is `price`.
    pub full_price: Dec,
    /// From `full_price` to `price` in percent, to 2 decimals. It is only for show.
    pub discount: Dec,
}

/// The price of an item on the list `id`. The lists must include all those that it is based on.
pub fn price(lists: &[Pricelist], id: i64, item: &Item, order: &Order) -> Res<Price> {
    let mut chain: Vec<(&Pricelist, Option<&Rule>)> = Vec::new();
    let mut next = Some(id);
    while let Some(id) = next {
        if chain.iter().any(|(list, _)| list.id == id) {
            return Err(Error::Invalid(
                "가격표가 서로를 기준으로 삼고 있어 가격을 계산할 수 없습니다.".to_string(),
            ));
        }
        let list = lists.iter().find(|list| list.id == id);
        let list = list.ok_or_else(|| Error::NotFound("가격표를 찾을 수 없습니다.".to_string()))?;
        let rule = select(&list.rules, item, order)?;
        next = match rule.map(|rule| rule.formula) {
            Some(Formula::Adjusted(Adjustment {
                base: Base::Pricelist(base),
                ..
            })) => Some(base),
            _ => None,
        };
        chain.push((list, rule));
    }

    // From the list that all others are based on.
    let units = ratio(&order.unit, &item.unit)?;
    let mut found: Option<Found> = None;
    for (list, rule) in chain.iter().rev() {
        let quote = Quote {
            item,
            units: &units,
            rate: list.rate,
        };
        found = Some(quote.apply(*rule, found.as_ref())?);
    }
    let found = found.ok_or_else(|| Error::Bug("no price list was looked at".to_string()))?;
    let price = found.price.dec()?;
    Ok(Price {
        price,
        rule: chain.first().and_then(|(_, rule)| rule.map(|rule| rule.id)),
        full_price: found.full_price.dec()?.max(price),
        discount: found.discount()?,
    })
}

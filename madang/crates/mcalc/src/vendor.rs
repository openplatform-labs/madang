//! Which of the vendors' prices a purchase takes.

use crate::exact::Exact;
use crate::money::rate_between;
use crate::unit::{Unit, ratio, reaches};
use mbase::{Date, Dec, Res};
use std::cmp::Reverse;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub id: i64,
    pub vendor: i64,
    /// Only for this variant of the product.
    pub variant: Option<i64>,
    pub sequence: i64,
    /// In `unit`.
    pub min_quantity: Dec,
    /// For one `unit`.
    pub price: Dec,
    /// In percent.
    pub discount: Dec,
    pub unit: Unit,
    /// What one unit of the company's currency costs in the offer's currency.
    pub rate: Dec,
    /// Both days count.
    pub start: Option<Date>,
    pub end: Option<Date>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Need {
    /// Without one, the first offer that fits decides on the vendor.
    pub vendor: Option<i64>,
    pub variant: i64,
    pub quantity: Dec,
    pub unit: Unit,
    pub date: Date,
}

/// The cheapest fitting offer of one vendor. If the need names none, it is the vendor whose offer comes first by
/// `sequence`, then with the largest minimum quantity, then with the lowest price, then with the lowest id.
pub fn choose<'a>(offers: &'a [Offer], need: &Need) -> Res<Option<&'a Offer>> {
    let mut fitting = Vec::new();
    for offer in offers {
        if offer.fits(need)? {
            fitting.push((offer, offer.net_price(&need.unit)?));
        }
    }
    let first = fitting
        .iter()
        .min_by_key(|(offer, _)| {
            let quantity = Reverse(offer.min_quantity);
            (offer.sequence, quantity, offer.price, offer.id)
        })
        .map(|(offer, _)| offer.vendor);
    let of_vendor = fitting
        .iter()
        .filter(|(offer, _)| Some(offer.vendor) == first);
    let cheapest = of_vendor.min_by(|(left, left_price), (right, right_price)| {
        let order = (left.sequence, left.id).cmp(&(right.sequence, right.id));
        left_price.compare(right_price).then(order)
    });
    Ok(cheapest.map(|(offer, _)| *offer))
}

impl Offer {
    /// After the discount, in the company's currency and for one `unit`, to 6 decimals.
    pub fn price_for(&self, unit: &Unit) -> Res<Dec> {
        self.net_price(unit)?.dec()
    }

    fn net_price(&self, unit: &Unit) -> Res<Exact> {
        let kept = Exact::one().sub(&Exact::percent(self.discount));
        let price = Exact::from(self.price).mul(&kept);
        Ok(price
            .mul(&ratio(unit, &self.unit)?)
            .mul(&rate_between(self.rate, Dec::ONE)?))
    }

    fn fits(&self, need: &Need) -> Res<bool> {
        let known = need.vendor.is_none_or(|vendor| vendor == self.vendor)
            && self.variant.is_none_or(|variant| variant == need.variant)
            && self.start.is_none_or(|start| start <= need.date)
            && self.end.is_none_or(|end| need.date <= end);
        Ok(known && reaches(need.quantity, &need.unit, self.min_quantity, &self.unit)?)
    }
}

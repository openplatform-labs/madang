use super::{Adjustment, Base, Formula, Item, Rule, Scope};
use crate::exact::Exact;
use crate::money::rate_between;
use mbase::{Dec, Res, Round};
use std::cmp::Ordering;

/// Prices for the unit asked for, not rounded.
pub(super) struct Found {
    pub price: Exact,
    pub full_price: Exact,
    rate: Dec,
}

impl Found {
    pub(super) fn discount(&self) -> Res<Dec> {
        if self.full_price.compare(&self.price) != Ordering::Greater {
            return Ok(Dec::ZERO);
        }
        let share = self.full_price.sub(&self.price).div(&self.full_price)?;
        let hundredth_of_percent = Dec::from_raw(10_000)?;
        share
            .mul(&Exact::from(Dec::from(100)))
            .round(hundredth_of_percent, Round::HalfUp)
    }
}

/// What a rule needs to know besides itself.
pub(super) struct Quote<'a> {
    pub item: &'a Item,
    /// How many of the product's unit are in the unit asked for.
    pub units: &'a Exact,
    /// Of the list.
    pub rate: Dec,
}

impl Quote<'_> {
    pub(super) fn apply(&self, rule: Option<&Rule>, under: Option<&Found>) -> Res<Found> {
        let Some(rule) = rule else {
            return Ok(self.plain(self.converted(self.item.list_price)?));
        };
        let adjustment = match rule.formula {
            Formula::Fixed(fixed) => {
                let own = matches!(rule.scope, Scope::Variant(_));
                let extra = if own { Dec::ZERO } else { self.item.extra };
                let price = self.in_unit(fixed).add(&self.converted(extra)?);
                return Ok(self.plain(price));
            }
            Formula::Adjusted(adjustment) => adjustment,
        };
        let base = match (adjustment.base, under) {
            (Base::Pricelist(_), Some(under)) => {
                let rate = rate_between(under.rate, self.rate)?;
                Found {
                    price: under.price.mul(&rate),
                    full_price: under.full_price.mul(&rate),
                    rate: self.rate,
                }
            }
            (Base::Cost, _) => self.plain(self.converted(self.item.cost)?),
            _ => self.plain(self.converted(self.item.list_price)?),
        };
        let price = self.adjust(&adjustment, &base.price)?;
        if adjustment.is_plain_discount() {
            return Ok(Found { price, ..base });
        }
        Ok(self.plain(price))
    }

    fn adjust(&self, by: &Adjustment, base: &Exact) -> Res<Exact> {
        let kept = Exact::one().sub(&Exact::percent(by.discount));
        let mut price = base.mul(&kept);
        if let Some(step) = by.round {
            price = Exact::from(price.round(step, Round::HalfUp)?);
        }
        price = price.add(&self.in_unit(by.surcharge));
        if let Some(margin) = by.min_margin {
            price = price.max(base.add(&self.in_unit(margin)));
        }
        if let Some(margin) = by.max_margin {
            price = price.min(base.add(&self.in_unit(margin)));
        }
        Ok(price)
    }

    /// From an amount of the company for the product's unit.
    fn converted(&self, amount: Dec) -> Res<Exact> {
        let rate = rate_between(Dec::ONE, self.rate)?;
        Ok(self.in_unit(amount).mul(&rate))
    }

    fn in_unit(&self, amount: Dec) -> Exact {
        Exact::from(amount).mul(self.units)
    }

    fn plain(&self, price: Exact) -> Found {
        Found {
            full_price: price.clone(),
            price,
            rate: self.rate,
        }
    }
}

impl Adjustment {
    /// The price before one is shown to the customer, so it must not be the cost.
    fn is_plain_discount(&self) -> bool {
        self.discount.is_positive()
            && self.base != Base::Cost
            && self.round.is_none()
            && self.surcharge.is_zero()
            && self.min_margin.is_none()
            && self.max_margin.is_none()
    }
}

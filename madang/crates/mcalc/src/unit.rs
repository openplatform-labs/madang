//! Units of measure. Only units with the same root convert into each other.

use crate::exact::Exact;
use mbase::{Dec, Error, Res, Round};
use std::cmp::Ordering;

/// `per` of this unit are `size` root units, so a minute is 1 per 60 where the hour is the root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unit {
    pub id: i64,
    /// The id of the root unit.
    pub root: i64,
    pub size: Dec,
    pub per: Dec,
}

/// A quantity in another unit, rounded to a multiple of `step`.
pub fn convert(quantity: Dec, from: &Unit, to: &Unit, step: Dec, mode: Round) -> Res<Dec> {
    Exact::from(quantity)
        .mul(&ratio(from, to)?)
        .round(step, mode)
}

/// The price for one `to`, given the price for one `from`, to 6 decimals.
pub fn convert_price(price: Dec, from: &Unit, to: &Unit) -> Res<Dec> {
    Exact::from(price).mul(&ratio(to, from)?).dec()
}

/// The quantity in whole packs, still in its own unit. That unit itself is not a pack: 2.5 kg stay as they are.
pub fn whole_packs(quantity: Dec, unit: &Unit, pack: &Unit, mode: Round) -> Res<Dec> {
    if unit.id == pack.id {
        return Ok(quantity);
    }
    let packs = convert(quantity, unit, pack, Dec::ONE, mode)?;
    Exact::from(packs).mul(&ratio(pack, unit)?).dec()
}

pub(crate) fn reaches(quantity: Dec, unit: &Unit, minimum: Dec, minimum_unit: &Unit) -> Res<bool> {
    let quantity = Exact::from(quantity).mul(&ratio(unit, minimum_unit)?);
    Ok(quantity.compare(&Exact::from(minimum)) != Ordering::Less)
}

/// How many `to` one `from` is.
pub(crate) fn ratio(from: &Unit, to: &Unit) -> Res<Exact> {
    if from.root != to.root {
        return Err(Error::Invalid(
            "서로 다른 종류의 단위로는 바꿀 수 없습니다.".to_string(),
        ));
    }
    from.in_root()?.div(&to.in_root()?)
}

impl Unit {
    fn in_root(&self) -> Res<Exact> {
        if !self.size.is_positive() || !self.per.is_positive() {
            return Err(Error::Invalid(
                "단위의 환산 비율은 0보다 커야 합니다.".to_string(),
            ));
        }
        Exact::from(self.size).div(&Exact::from(self.per))
    }
}

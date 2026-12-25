//! Amounts in a currency, whose smallest amount is its `step`, such as 0.01 or 1.

use crate::exact::Exact;
use crate::share::round_all;
use mbase::{Dec, Error, Res, Round};

pub fn round(amount: Dec, step: Dec) -> Res<Dec> {
    Exact::from(amount).round(step, Round::HalfUp)
}

pub fn percent_of(amount: Dec, percent: Dec, step: Dec) -> Res<Dec> {
    let part = Exact::from(amount).mul(&Exact::percent(percent));
    part.round(step, Round::HalfUp)
}

/// A rate is what one unit of the company's currency costs in another, so the company's own is 1. `step` is that of
/// the target.
pub fn convert(amount: Dec, from_rate: Dec, to_rate: Dec, step: Dec) -> Res<Dec> {
    let converted = Exact::from(amount).mul(&rate_between(from_rate, to_rate)?);
    converted.round(step, Round::HalfUp)
}

/// Converts amounts that belong together, such as the lines of a document or of an entry with its credits below zero.
/// They come to their converted sum, and each is its own converted amount, rounded up or down.
pub fn convert_all(amounts: &[Dec], from_rate: Dec, to_rate: Dec, step: Dec) -> Res<Vec<Dec>> {
    let rate = rate_between(from_rate, to_rate)?;
    let converted: Vec<Exact> = amounts
        .iter()
        .map(|amount| Exact::from(*amount).mul(&rate))
        .collect();
    round_all(&converted, step)
}

pub(crate) fn rate_between(from_rate: Dec, to_rate: Dec) -> Res<Exact> {
    if !from_rate.is_positive() || !to_rate.is_positive() {
        return Err(Error::Invalid("환율은 0보다 커야 합니다.".to_string()));
    }
    Exact::from(to_rate).div(&Exact::from(from_rate))
}

/// How many decimals show every multiple of `step`.
pub fn digits(step: Dec) -> usize {
    let mut unit = Dec::ONE.raw();
    let mut digits: usize = 0;
    while unit > 1 && step.raw().checked_rem(unit) != Some(0) {
        unit = unit.wrapping_div(10);
        digits = digits.saturating_add(1);
    }
    digits
}

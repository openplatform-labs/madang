//! Dividing and rounding amounts without losing a unit.

use crate::exact::Exact;
use mbase::{Dec, Error, Res, Round};
use std::cmp::{Ordering, Reverse};

/// Divides `total`, a multiple of `step`, in proportion to the weights. The parts add up to exactly `total`, and each
/// is less than one step from its exact share. If all weights are zero, they count as equal.
pub fn allocate(total: Dec, weights: &[Dec], step: Dec) -> Res<Vec<Dec>> {
    let units = whole_steps(total, step)?;
    if units == 0 {
        return Ok(weights.iter().map(|_| Dec::ZERO).collect());
    }
    if weights.is_empty() {
        return Err(Error::Invalid(
            "금액을 나누어 받을 대상이 없습니다.".to_string(),
        ));
    }
    let above = weights.iter().any(|weight| weight.is_positive());
    let below = weights.iter().any(|weight| weight.is_negative());
    if above && below {
        return allocate_signed(total, weights, step);
    }
    let same = !above && !below;
    let mut largest_first: Vec<(u128, usize)> = Vec::new();
    for (index, weight) in weights.iter().enumerate() {
        let size = if same { 1 } else { weight.raw().unsigned_abs() };
        largest_first.push((size, index));
    }
    largest_first.sort_by_key(|(size, index)| (Reverse(*size), *index));
    let sizes: Vec<u128> = largest_first.iter().map(|(size, _)| *size).collect();
    let parts = ledger_core::allocate(units.unsigned_abs(), &sizes).ok_or(Error::Overflow)?;

    let mut placed: Vec<(usize, Dec)> = Vec::new();
    for ((_, index), part) in largest_first.iter().zip(parts.iter()) {
        placed.push((*index, in_steps(*part, units < 0, step)?));
    }
    placed.sort_by_key(|(index, _)| *index);
    Ok(placed.iter().map(|(_, part)| *part).collect())
}

/// A weight below zero takes away, so the other parts come to more than `total`.
fn allocate_signed(total: Dec, weights: &[Dec], step: Dec) -> Res<Vec<Dec>> {
    let weights: Vec<Exact> = weights.iter().map(|weight| Exact::from(*weight)).collect();
    let sum = Exact::sum(&weights);
    if sum.is_zero() {
        return Err(Error::Invalid(
            "나누는 기준의 합이 0이어서 금액을 나눌 수 없습니다.".to_string(),
        ));
    }
    let each = Exact::from(total).div(&sum)?;
    let shares: Vec<Exact> = weights.iter().map(|weight| weight.mul(&each)).collect();
    round_all(&shares, step)
}

/// Rounds each value up or down to a multiple of `step`, so that together they come to their rounded sum. A value that
/// is a multiple already stays. The others go to the nearest one, except for the few largest that have to give way.
pub(crate) fn round_all(values: &[Exact], step: Dec) -> Res<Vec<Dec>> {
    let mut rounded = Vec::new();
    for value in values {
        rounded.push(value.round(step, Round::HalfUp)?);
    }
    let total = Exact::sum(values).round(step, Round::HalfUp)?;
    let missing = whole_steps(total.sub(Dec::sum(&rounded)?)?, step)?;
    if missing == 0 {
        return Ok(rounded);
    }

    // Those that rounding moved the wrong way. As it moves none by more than a half, they are enough.
    let (wrong, change) = if missing > 0 {
        (Ordering::Less, step)
    } else {
        (Ordering::Greater, step.neg()?)
    };
    let mut largest_first: Vec<(Reverse<Dec>, usize)> = Vec::new();
    for (index, (value, near)) in values.iter().zip(rounded.iter()).enumerate() {
        if Exact::from(*near).compare(value) == wrong {
            largest_first.push((Reverse(value.dec()?.abs()?), index));
        }
    }
    largest_first.sort();
    let count = usize::try_from(missing.unsigned_abs()).map_err(|_| Error::Overflow)?;
    for (_, index) in largest_first.iter().take(count) {
        if let Some(near) = rounded.get_mut(*index) {
            *near = near.add(change)?;
        }
    }
    Ok(rounded)
}

fn whole_steps(total: Dec, step: Dec) -> Res<i128> {
    if !step.is_positive() || total.raw().checked_rem(step.raw()) != Some(0) {
        return Err(Error::Invalid(
            "나눌 금액이 반올림 단위의 배수가 아닙니다.".to_string(),
        ));
    }
    total.raw().checked_div(step.raw()).ok_or(Error::Overflow)
}

fn in_steps(count: u128, negative: bool, step: Dec) -> Res<Dec> {
    let count = i128::try_from(count).map_err(|_| Error::Overflow)?;
    let size = Dec::from_raw(count.checked_mul(step.raw()).ok_or(Error::Overflow)?)?;
    if negative { size.neg() } else { Ok(size) }
}

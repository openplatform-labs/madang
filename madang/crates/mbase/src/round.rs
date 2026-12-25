use crate::error::{Error, Res};
use std::cmp::Ordering;

/// Every mode works on the magnitude, so rounding `-x` gives minus the rounding of `x`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Round {
    /// To the nearest, a tie away from zero.
    HalfUp,
    /// To the nearest, a tie to the even neighbour.
    HalfEven,
    /// To the nearest, a tie toward zero.
    HalfDown,
    /// Away from zero.
    Up,
    /// Toward zero.
    Down,
}

/// `num / den` as an integer.
pub fn div_round(num: i128, den: i128, mode: Round) -> Res<i128> {
    if den == 0 {
        return Err(Error::Invalid("0으로 나눌 수 없습니다.".to_string()));
    }
    let quotient = num.checked_div(den).ok_or(Error::Overflow)?;
    let rest = num.checked_rem(den).ok_or(Error::Overflow)?.unsigned_abs();
    if rest == 0 {
        return Ok(quotient);
    }
    // Comparing with the other part, not `2 * rest`, can't overflow.
    let other_part = den.unsigned_abs().saturating_sub(rest);
    let grow = match (mode, rest.cmp(&other_part)) {
        (Round::Up, _) => true,
        (Round::Down, _) => false,
        (_, Ordering::Greater) => true,
        (_, Ordering::Less) => false,
        (Round::HalfUp, Ordering::Equal) => true,
        (Round::HalfDown, Ordering::Equal) => false,
        (Round::HalfEven, Ordering::Equal) => quotient & 1 != 0,
    };
    if !grow {
        return Ok(quotient);
    }
    let away = if (num < 0) == (den < 0) { 1 } else { -1 };
    quotient.checked_add(away).ok_or(Error::Overflow)
}

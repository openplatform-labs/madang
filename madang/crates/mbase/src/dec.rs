use crate::error::{Error, Res};
use crate::round::{Round, div_round};
use std::fmt;

const DIGITS: usize = 6;
const SCALE: i128 = 1_000_000;
const LIMIT: i128 = 1_000_000_000_000_000 * SCALE;

/// A decimal with six fraction digits and a magnitude below 10^15.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Dec(i128);

impl Dec {
    pub const ZERO: Dec = Dec(0);
    pub const ONE: Dec = Dec(SCALE);

    /// From millionths.
    pub fn from_raw(raw: i128) -> Res<Dec> {
        if raw > -LIMIT && raw < LIMIT {
            Ok(Dec(raw))
        } else {
            Err(Error::Overflow)
        }
    }

    /// In millionths.
    pub fn raw(&self) -> i128 {
        self.0
    }

    pub fn from_int(value: i64) -> Res<Dec> {
        Dec::from_raw(
            i128::from(value)
                .checked_mul(SCALE)
                .ok_or(Error::Overflow)?,
        )
    }

    /// Reads digits with an optional `-` and one optional `.`. Spaces, `+`, commas and exponents are refused.
    pub fn parse(text: &str) -> Res<Dec> {
        let (negative, digits) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
        let plain = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
        if (whole.is_empty() && fraction.is_empty()) || !plain(whole) || !plain(fraction) {
            return Err(Error::Invalid("숫자 형식이 올바르지 않습니다.".to_string()));
        }
        let fraction = fraction.trim_end_matches('0');
        if fraction.len() > DIGITS {
            return Err(Error::Invalid(format!(
                "소수점 아래는 {DIGITS}자리까지만 쓸 수 있습니다."
            )));
        }
        let mut raw: i128 = 0;
        for character in whole.chars().chain(fraction.chars()) {
            raw = append_digit(raw, character.to_digit(10).unwrap_or(0))?;
        }
        for _ in fraction.len()..DIGITS {
            raw = append_digit(raw, 0)?;
        }
        Dec::from_raw(if negative { raw.wrapping_neg() } else { raw })
    }

    pub fn is_zero(&self) -> bool {
        self.0 == 0
    }

    pub fn is_negative(&self) -> bool {
        self.0 < 0
    }

    pub fn is_positive(&self) -> bool {
        self.0 > 0
    }

    pub fn neg(&self) -> Res<Dec> {
        Dec::from_raw(self.0.wrapping_neg())
    }

    pub fn abs(&self) -> Res<Dec> {
        if self.is_negative() {
            self.neg()
        } else {
            Ok(*self)
        }
    }

    pub fn add(&self, other: Dec) -> Res<Dec> {
        Dec::from_raw(self.0.checked_add(other.0).ok_or(Error::Overflow)?)
    }

    pub fn sub(&self, other: Dec) -> Res<Dec> {
        Dec::from_raw(self.0.checked_sub(other.0).ok_or(Error::Overflow)?)
    }

    pub fn sum(values: &[Dec]) -> Res<Dec> {
        values
            .iter()
            .try_fold(Dec::ZERO, |total, value| total.add(*value))
    }

    /// Rounded to six digits, a tie away from zero.
    // A product that doesn't fit an `i128` is at least 10^26, so refusing it here loses no valid result.
    pub fn mul(&self, other: Dec) -> Res<Dec> {
        let product = self.0.checked_mul(other.0).ok_or(Error::Overflow)?;
        Dec::from_raw(div_round(product, SCALE, Round::HalfUp)?)
    }

    /// Rounded to six digits, a tie away from zero. Dividing by zero is `Invalid`.
    pub fn div(&self, other: Dec) -> Res<Dec> {
        self.mul_div(Dec::ONE, other)
    }

    /// `self * by / per`, rounded once. The product itself has to stay below about 1.7 * 10^26.
    pub fn mul_div(&self, by: Dec, per: Dec) -> Res<Dec> {
        let product = self.0.checked_mul(by.0).ok_or(Error::Overflow)?;
        Dec::from_raw(div_round(product, per.0, Round::HalfUp)?)
    }

    /// To a multiple of `step`, which has to be above zero.
    pub fn round_step(&self, step: Dec, mode: Round) -> Res<Dec> {
        if !step.is_positive() {
            return Err(Error::Invalid(
                "반올림 단위는 0보다 커야 합니다.".to_string(),
            ));
        }
        let count = div_round(self.0, step.0, mode)?;
        Dec::from_raw(count.checked_mul(step.0).ok_or(Error::Overflow)?)
    }

    /// To `digits` fraction digits, a tie away from zero.
    pub fn round_digits(&self, digits: usize) -> Res<Dec> {
        self.round_step(Dec(unit(digits)), Round::HalfUp)
    }

    /// Exactly `digits` fraction digits, at most 6, a tie away from zero: `1234.50`.
    pub fn fixed(&self, digits: usize) -> String {
        let (sign, whole, fraction) = self.parts(digits);
        join(sign, &whole, &fraction)
    }

    /// Like `fixed`, with a comma between thousands: `1,234.50`.
    pub fn grouped(&self, digits: usize) -> String {
        let (sign, whole, fraction) = self.parts(digits);
        let mut spaced = String::new();
        let mut left = whole.len();
        for digit in whole.chars() {
            if left < whole.len() && left % 3 == 0 {
                spaced.push(',');
            }
            spaced.push(digit);
            left = left.saturating_sub(1);
        }
        join(sign, &spaced, &fraction)
    }

    /// For people to read, exactly: `1,234.5`.
    pub fn shown(&self) -> String {
        let text = self.to_string();
        let digits = text.split_once('.').map_or(0, |(_, rest)| rest.len());
        self.grouped(digits)
    }

    /// Sign, whole digits and fraction digits. A value that rounds to zero has no sign.
    fn parts(&self, digits: usize) -> (&'static str, String, String) {
        let unit = unit(digits);
        // The magnitude can round up to 10^15, which text can show though a `Dec` can't hold it.
        let half_up = self.0.wrapping_abs().saturating_add(unit / 2);
        let rounded = half_up.saturating_sub(half_up.checked_rem(unit).unwrap_or(0));
        let sign = if self.is_negative() && rounded != 0 {
            "-"
        } else {
            ""
        };
        let mut fraction = format!("{:06}", rounded % SCALE);
        fraction.truncate(digits.min(DIGITS));
        (sign, (rounded / SCALE).to_string(), fraction)
    }
}

/// The shortest text that `parse` reads back as the same value.
impl fmt::Display for Dec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (sign, whole, fraction) = self.parts(DIGITS);
        f.pad(&join(sign, &whole, fraction.trim_end_matches('0')))
    }
}

impl From<i32> for Dec {
    fn from(value: i32) -> Dec {
        Dec(i128::from(value).wrapping_mul(SCALE))
    }
}

/// The raw value of one unit in the last of `digits` fraction digits.
fn unit(digits: usize) -> i128 {
    match digits {
        0 => 1_000_000,
        1 => 100_000,
        2 => 10_000,
        3 => 1_000,
        4 => 100,
        5 => 10,
        _ => 1,
    }
}

fn append_digit(raw: i128, digit: u32) -> Res<i128> {
    raw.checked_mul(10)
        .and_then(|tens| tens.checked_add(i128::from(digit)))
        .ok_or(Error::Overflow)
}

fn join(sign: &str, whole: &str, fraction: &str) -> String {
    if fraction.is_empty() {
        format!("{sign}{whole}")
    } else {
        format!("{sign}{whole}.{fraction}")
    }
}

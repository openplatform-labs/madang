use crate::natural::Natural;
use mbase::{Dec, Error, Res, Round, div_round};
use std::cmp::Ordering;

const MILLIONTHS: u128 = 1_000_000;

/// A fraction that is never rounded, so that a rule rounds once and only where it says so.
#[derive(Debug, Clone)]
pub(crate) struct Exact {
    negative: bool,
    over: Natural,
    under: Natural,
}

impl Exact {
    pub(crate) fn zero() -> Exact {
        Exact::from(Dec::ZERO)
    }

    pub(crate) fn one() -> Exact {
        Exact::from(Dec::ONE)
    }

    pub(crate) fn percent(value: Dec) -> Exact {
        Exact {
            under: Natural::from_u128(MILLIONTHS.wrapping_mul(100)),
            ..Exact::from(value)
        }
    }

    pub(crate) fn add(&self, other: &Exact) -> Exact {
        if self.under == other.under {
            return self.with_sum(&self.over, other, &other.over, self.under.clone());
        }
        let mine = self.over.mul(&other.under);
        let theirs = other.over.mul(&self.under);
        self.with_sum(&mine, other, &theirs, self.under.mul(&other.under))
    }

    pub(crate) fn sub(&self, other: &Exact) -> Exact {
        self.add(&other.neg())
    }

    pub(crate) fn mul(&self, other: &Exact) -> Exact {
        Exact {
            negative: self.negative != other.negative,
            over: self.over.mul(&other.over),
            under: self.under.mul(&other.under),
        }
        .reduced()
    }

    pub(crate) fn div(&self, other: &Exact) -> Res<Exact> {
        if other.is_zero() {
            return Err(Error::Invalid("0으로 나눌 수 없습니다.".to_string()));
        }
        Ok(self.mul(&Exact {
            negative: other.negative,
            over: other.under.clone(),
            under: other.over.clone(),
        }))
    }

    pub(crate) fn neg(&self) -> Exact {
        Exact {
            negative: !self.negative,
            ..self.clone()
        }
    }

    pub(crate) fn sum(values: &[Exact]) -> Exact {
        values
            .iter()
            .fold(Exact::zero(), |total, value| total.add(value))
    }

    pub(crate) fn is_zero(&self) -> bool {
        self.over.is_zero()
    }

    pub(crate) fn compare(&self, other: &Exact) -> Ordering {
        let difference = self.sub(other);
        if difference.is_zero() {
            Ordering::Equal
        } else if difference.negative {
            Ordering::Less
        } else {
            Ordering::Greater
        }
    }

    pub(crate) fn min(self, other: Exact) -> Exact {
        if self.compare(&other) == Ordering::Greater {
            other
        } else {
            self
        }
    }

    pub(crate) fn max(self, other: Exact) -> Exact {
        if self.compare(&other) == Ordering::Less {
            other
        } else {
            self
        }
    }

    /// To a multiple of `step`.
    pub(crate) fn round(&self, step: Dec, mode: Round) -> Res<Dec> {
        let units = self.units(step, mode)?;
        Dec::from_raw(units.checked_mul(step.raw()).ok_or(Error::Overflow)?)
    }

    /// The nearest `Dec`.
    pub(crate) fn dec(&self) -> Res<Dec> {
        Dec::from_raw(self.units(Dec::from_raw(1)?, Round::HalfUp)?)
    }

    fn units(&self, step: Dec, mode: Round) -> Res<i128> {
        if !step.is_positive() {
            return Err(Error::Invalid(
                "반올림 단위는 0보다 커야 합니다.".to_string(),
            ));
        }
        let count = self.div(&Exact::from(step))?;
        let quarters = count.quarters().ok_or(Error::Overflow)?;
        let units = match mode {
            Round::HalfUp => ledger_core::split_half_up(quarters, 4).and_then(signed),
            _ => Some(div_round(
                signed(quarters).ok_or(Error::Overflow)?,
                4,
                mode,
            )?),
        };
        let units = units.ok_or(Error::Overflow)?;
        Ok(if self.negative {
            units.wrapping_neg()
        } else {
            units
        })
    }

    /// The magnitude in quarters. Every mode rounds these as it would the number itself: a part below or above a half
    /// counts as one quarter or three.
    fn quarters(&self) -> Option<u128> {
        let (whole, rest) = self.over.div_rem(&self.under)?;
        let other_part = self.under.sub(&rest);
        let part: u128 = match rest.compare(&other_part) {
            _ if rest.is_zero() => 0,
            Ordering::Less => 1,
            Ordering::Equal => 2,
            Ordering::Greater => 3,
        };
        whole.to_u128()?.checked_mul(4)?.checked_add(part)
    }

    fn with_sum(&self, mine: &Natural, other: &Exact, theirs: &Natural, under: Natural) -> Exact {
        let (negative, over) = if self.negative == other.negative {
            (self.negative, mine.add(theirs))
        } else if mine.compare(theirs) == Ordering::Less {
            (other.negative, theirs.sub(mine))
        } else {
            (self.negative, mine.sub(theirs))
        };
        Exact {
            negative,
            over,
            under,
        }
        .reduced()
    }

    /// In lowest terms if it has grown beyond 64 bits. Before that, reducing costs more than it saves.
    fn reduced(self) -> Exact {
        if self.under.to_u128().is_some_and(|under| under >> 64 == 0) {
            return self;
        }
        let divisor = self.over.common_divisor(&self.under);
        match (self.over.div_rem(&divisor), self.under.div_rem(&divisor)) {
            (Some((over, _)), Some((under, _))) => Exact {
                negative: self.negative,
                over,
                under,
            },
            _ => self,
        }
    }
}

impl From<Dec> for Exact {
    fn from(value: Dec) -> Exact {
        Exact {
            negative: value.is_negative(),
            over: Natural::from_u128(value.raw().unsigned_abs()),
            under: Natural::from_u128(MILLIONTHS),
        }
    }
}

fn signed(value: u128) -> Option<i128> {
    i128::try_from(value).ok()
}

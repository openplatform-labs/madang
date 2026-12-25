//! Payment terms: how much is due when.

use crate::money;
use mbase::{Date, Dec, Error, Res};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Term {
    pub portion: Portion,
    pub due: Due,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Portion {
    Percent(Dec),
    Fixed(Dec),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Due {
    Days(i32),
    /// Days after the end of the month.
    MonthEnd(i32),
    /// Days after the end of the next month.
    NextMonthEnd(i32),
    /// A day of the month after the one that `days` later is in, or its last day if it is shorter. Day 0 is the end of
    /// the earlier month.
    DayOfNextMonth {
        days: i32,
        day: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Installment {
    pub due: Date,
    pub amount: Dec,
}

impl Due {
    pub fn date(&self, from: Date) -> Res<Date> {
        match *self {
            Due::Days(days) => from.add_days(days),
            Due::MonthEnd(days) => from.month_end().add_days(days),
            Due::NextMonthEnd(days) => from.add_months(1)?.month_end().add_days(days),
            Due::DayOfNextMonth { days, day } => {
                let end = from.add_days(days)?.month_end();
                let next_end = end.add_days(1)?.month_end();
                let (year, month, last_day) = next_end.ymd();
                if day == 0 {
                    Ok(end)
                } else {
                    Date::from_ymd(year, month, day.min(last_day))
                }
            }
        }
    }
}

/// Whether the terms can be used: at least one, each percentage from 0 to 100, and the percentages 100 in all.
pub fn check(terms: &[Term]) -> Res<()> {
    let mut percent = Dec::ZERO;
    for term in terms {
        let (Portion::Percent(value) | Portion::Fixed(value)) = term.portion;
        if value.is_negative() {
            return Err(Error::Invalid(
                "지급 조건의 비율과 금액은 0 이상이어야 합니다.".to_string(),
            ));
        }
        if let Portion::Percent(value) = term.portion {
            percent = percent.add(value)?;
        }
    }
    if percent != Dec::from(100) {
        return Err(Error::Invalid(
            "지급 조건의 비율을 모두 더하면 100%가 되어야 합니다.".to_string(),
        ));
    }
    Ok(())
}

/// One installment for each term, in the same order. The last one takes all that is left, so that they add up to
/// `total`, and none takes more than is left. A refund's `total` is negative, and so are its installments.
pub fn installments(terms: &[Term], total: Dec, from: Date, step: Dec) -> Res<Vec<Installment>> {
    check(terms)?;
    let mut left = total;
    let mut installments = Vec::new();
    for (index, term) in terms.iter().enumerate() {
        let is_last = index.saturating_add(1) == terms.len();
        let amount = match term.portion {
            _ if is_last => left,
            Portion::Percent(percent) => at_most(money::percent_of(total, percent, step)?, left),
            Portion::Fixed(amount) => {
                let amount = money::round(amount, step)?;
                let signed = if total.is_negative() {
                    amount.neg()?
                } else {
                    amount
                };
                at_most(signed, left)
            }
        };
        left = left.sub(amount)?;
        installments.push(Installment {
            due: term.due.date(from)?,
            amount,
        });
    }
    Ok(installments)
}

/// The smaller one of two amounts that are not on different sides of zero.
fn at_most(amount: Dec, left: Dec) -> Dec {
    if amount.raw().unsigned_abs() <= left.raw().unsigned_abs() {
        amount
    } else {
        left
    }
}

//! The days that a report about sales is asked for: from the month before the last one until today, if nobody says so
//! otherwise. And how the month goes, for the figures on the home page.

use crate::refuse;
use mbase::{Date, Dec, Res};
use mkernel::*;
use mui::Param;

const MONTHS: i32 = 2;
/// The months in the small line of a figure.
const TREND: i32 = 6;

pub fn since() -> Param {
    Param::date("since", "시작일").default_with(usual_start)
}

pub fn until() -> Param {
    Param::date("until", "종료일").default_with(this_day)
}

/// The records whose `date` is one of these days. A day that isn't given is no limit.
pub fn within(params: &Vals, date: &str) -> Res<Domain> {
    let (since, until) = (params.value("since"), params.value("until"));
    if let (Value::Date(since), Value::Date(until)) = (&since, &until)
        && since > until
    {
        return Err(refuse("'종료일'은 시작일보다 빠를 수 없습니다."));
    }
    let mut days = Domain::All;
    if let Value::Date(since) = since {
        days = days.and(field(date).ge(since));
    }
    if let Value::Date(until) = until {
        days = days.and(field(date).le(until));
    }
    Ok(days)
}

/// How much came in this month, and in the months until now.
#[derive(Debug, Clone, PartialEq)]
pub struct MonthSoFar {
    pub sum: Dec,
    /// How many records it is made of.
    pub count: usize,
    /// For `StatValue::trend`. The last one is `sum`.
    pub trend: Vec<Dec>,
}

/// Adds up the amount of these records by the month of a date field. `None` if there is nothing in all these months.
pub fn month_so_far(
    tx: &mut Tx,
    model: &str,
    records: Domain,
    date: &str,
    amount: &str,
) -> Res<Option<MonthSoFar>> {
    let month = tx.today().month_start();
    let first = month.add_months(1i32.saturating_sub(TREND))?;
    let since = records.and(field(date).ge(first));
    let mut months = Vec::new();
    let mut count = 0usize;
    for group in tx.group(model, since, &[&format!("{date}:month")], &[amount])? {
        if let (Some(Value::Date(start)), Some(sum)) = (group.keys.first(), group.sums.first()) {
            months.push((*start, *sum));
            if *start == month {
                count = group.count;
            }
        }
    }
    if months.is_empty() {
        return Ok(None);
    }
    let in_month = |start: Date| {
        let found = months.iter().find(|(known, _)| *known == start);
        found.map_or(Dec::ZERO, |(_, sum)| *sum)
    };
    let mut trend = Vec::new();
    for back in (0..TREND).rev() {
        trend.push(in_month(month.add_months(back.saturating_neg())?));
    }
    Ok(Some(MonthSoFar {
        sum: in_month(month),
        count,
        trend,
    }))
}

fn usual_start(tx: &mut Tx) -> Res<Input> {
    let start = tx.today().month_start();
    Ok(Input::from(start.add_months(MONTHS.saturating_neg())?))
}

fn this_day(tx: &mut Tx) -> Res<Input> {
    Ok(Input::from(tx.today()))
}

//! Groups of dates: `date:month` and its like.

use crate::spot::{split_period, spot};
use mbase::{Date, DateTime, Error, Res, Zone};
use mkernel::{Registry, Tx, Value};

/// What records are grouped by, as people say it: `상태`, `날짜(월)`.
pub fn way_label(registry: &Registry, model: &str, text: &str) -> Res<String> {
    let (path, period) = split_period(text);
    let label = &spot(registry, model, path)?.field.label;
    let period = match period {
        Some("day") => "일",
        Some("week") => "주",
        Some("month") => "월",
        Some("quarter") => "분기",
        Some("year") => "년",
        _ => return Ok(label.clone()),
    };
    Ok(format!("{label}({period})"))
}

/// All periods from the first to the last of `starts`, also those in which nothing happened, but at most the last `limit`.
/// `starts` are the first days of periods in ascending order.
pub fn without_gaps(tx: &Tx, starts: &[Value], period: &str, limit: usize) -> Res<Vec<Value>> {
    let (Some(first), Some(last)) = (starts.first(), starts.last()) else {
        return Ok(Vec::new());
    };
    let mut found = vec![last.clone()];
    let mut here = last.clone();
    while here > *first && found.len() < limit {
        let Some(day) = day_of(&here, tx.zone()) else {
            break;
        };
        let day = before(day, period)?;
        here = match here {
            Value::DateTime(_) => Value::DateTime(DateTime::start_of(day, tx.zone())?),
            _ => Value::Date(day),
        };
        found.push(here.clone());
    }
    found.reverse();
    Ok(found)
}

pub fn day_of(value: &Value, zone: Zone) -> Option<Date> {
    match value {
        Value::Date(day) => Some(*day),
        Value::DateTime(time) => Some(time.date_in(zone)),
        _ => None,
    }
}

fn before(start: Date, period: &str) -> Res<Date> {
    match period {
        "day" => start.add_days(-1),
        "week" => start.add_days(-7),
        "month" => start.add_months(-1),
        "quarter" => start.add_months(-3),
        "year" => start.add_months(-12),
        other => Err(Error::Bug(format!("{other} is not a period"))),
    }
}

/// Short enough for the axis of a chart.
pub fn short_label(start: Date, period: &str) -> String {
    let (year, month, day) = start.ymd();
    match period {
        "month" => format!("{year}-{month:02}"),
        "quarter" => {
            let quarter = month.saturating_add(2).checked_div(3).unwrap_or(1);
            format!("{year} {quarter}분기")
        }
        "year" => format!("{year}년"),
        _ => format!("{month:02}-{day:02}"),
    }
}

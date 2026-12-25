//! Closed periods.

use super::{MODEL, of};
use crate::entry;
use mbase::{Date, Error, Res};
use mkernel::*;

/// The first day that entries of this company can have, or `None` if nothing is closed.
pub fn earliest(tx: &mut Tx, company: i64) -> Res<Option<Date>> {
    let settings = of(tx, company)?;
    let (soft, hard) = tx.sudo(|tx| {
        Ok((
            tx.date(MODEL, settings, "lock_date")?,
            tx.date(MODEL, settings, "closed_through")?,
        ))
    })?;
    match soft.max(hard) {
        Some(last) => Ok(Some(last.add_days(1)?)),
        None => Ok(None),
    }
}

/// This day, or if its period is closed, the first one that is open.
pub fn open_day(tx: &mut Tx, company: i64, date: Date) -> Res<Date> {
    let earliest = earliest(tx, company)?;
    Ok(earliest.map_or(date, |first| first.max(date)))
}

/// Refuses a day in a closed period, and says which one is possible.
pub fn check_open(tx: &mut Tx, company: i64, date: Date) -> Res<()> {
    match earliest(tx, company)? {
        Some(first) if date < first => Err(Error::Invalid(format!(
            "{}은(는) 마감된 기간입니다. 쓸 수 있는 가장 이른 날짜는 {}입니다.",
            date.korean(),
            first.korean()
        ))),
        _ => Ok(()),
    }
}

/// The first day of the fiscal year that this day is in.
pub fn fiscal_start(tx: &mut Tx, company: i64, date: Date) -> Res<Date> {
    let settings = of(tx, company)?;
    let first = tx.sudo(|tx| tx.int(MODEL, settings, "fiscal_month"))?;
    let first = u32::try_from(first).unwrap_or(1).clamp(1, 12);
    let start = Date::from_ymd(date.year(), first, 1)?;
    if start <= date {
        Ok(start)
    } else {
        start.add_months(-12)
    }
}

/// What is closed for good stays closed, so there must be no work left in it.
pub(super) fn close(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let until = tx.date(MODEL, *id, "hard_lock_date")?;
        let before = tx.date(MODEL, *id, "closed_through")?;
        if until < before {
            return Err(Error::Invalid(format!(
                "'확정 마감일'은 {}보다 앞당기거나 비울 수 없습니다.",
                before.map_or(String::new(), |date| date.korean())
            )));
        }
        let Some(until) = until else {
            continue;
        };
        if until > tx.today() {
            return Err(Error::Invalid(
                "'확정 마감일'은 오늘까지만 정할 수 있습니다.".to_string(),
            ));
        }
        let drafts = field("company_id")
            .eq(tx.link(MODEL, *id, "company_id")?)
            .and(field("state").eq("draft"))
            .and(field("date").le(until));
        let drafts = tx.count(entry::MODEL, drafts)?;
        if drafts > 0 {
            return Err(Error::Invalid(format!(
                "'확정 마감일'까지의 초안이 {drafts}건 있습니다. 먼저 전기하거나 취소해 주십시오."
            )));
        }
        tx.set(MODEL, *id, "closed_through", until)?;
    }
    Ok(())
}

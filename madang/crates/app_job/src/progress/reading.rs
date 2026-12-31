//! What the readings say, now or at the end of a day.

use super::MODEL;
use mbase::{Date, Dec, Res};
use mkernel::{Query, Tx, field};

pub const WHOLE: i32 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Standing {
    pub percent: Dec,
    pub measured_on: Option<Date>,
    /// The first day on which anything was done.
    pub begun_on: Option<Date>,
    /// The day since which all of it is done.
    pub finished_on: Option<Date>,
}

/// Of one of the lowest elements. The last reading of a day is the one that holds. Runs without the rights of the user.
pub fn standing(tx: &mut Tx, element: i64, day: Option<Date>) -> Res<Standing> {
    tx.sudo(|tx| {
        let mut own = field("element_id").eq(element);
        if let Some(day) = day {
            own = own.and(field("date").le(day));
        }
        let mut now = Standing::default();
        for id in tx.page(MODEL, &Query::new(own).order("date, id"))? {
            let date = tx.date(MODEL, id, "date")?;
            now.percent = tx.dec(MODEL, id, "percent")?;
            now.measured_on = date;
            if now.percent.is_positive() {
                now.begun_on = now.begun_on.or(date);
            }
            now.finished_on = if now.percent == Dec::from(WHOLE) {
                now.finished_on.or(date)
            } else {
                None
            };
        }
        Ok(now)
    })
}

use crate::error::{Error, Res};
use std::fmt;

/// Days from 0001-01-01 to 1970-01-01.
const EPOCH: i64 = 719_162;
/// Days in 400 years, after which the calendar repeats.
const CYCLE: i64 = 146_097;
const FIRST_YEAR: i32 = 1;
const LAST_YEAR: i32 = 9999;
const WEEKDAYS: [&str; 7] = ["월", "화", "수", "목", "금", "토", "일"];

/// A day of the Gregorian calendar from 0001-01-01 to 9999-12-31, kept as days since 1970-01-01.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date(i32);

impl Date {
    pub const EPOCH: Date = Date(0);

    pub fn from_days(days: i32) -> Res<Date> {
        let ordinal = i64::from(days).wrapping_add(EPOCH);
        if (0..days_before_year(LAST_YEAR.wrapping_add(1))).contains(&ordinal) {
            Ok(Date(days))
        } else {
            Err(Error::Overflow)
        }
    }

    /// Days since 1970-01-01.
    pub fn days(&self) -> i32 {
        self.0
    }

    pub fn from_ymd(year: i32, month: u32, day: u32) -> Res<Date> {
        if !(FIRST_YEAR..=LAST_YEAR).contains(&year) || day < 1 || day > days_in_month(year, month)
        {
            return Err(Error::Invalid(format!(
                "없는 날짜입니다: {year}-{month}-{day}"
            )));
        }
        let mut ordinal = days_before_year(year)
            .wrapping_add(i64::from(day))
            .wrapping_sub(1);
        for earlier in 1..month {
            ordinal = ordinal.wrapping_add(i64::from(days_in_month(year, earlier)));
        }
        let days = i32::try_from(ordinal.wrapping_sub(EPOCH)).map_err(|_| Error::Overflow)?;
        Ok(Date(days))
    }

    /// Reads exactly `YYYY-MM-DD`.
    pub fn parse(text: &str) -> Res<Date> {
        let parts: Vec<&str> = text.split('-').collect();
        let [year, month, day] = parts.as_slice() else {
            return Err(bad_date(text));
        };
        let numbers = (digits(year, 4), digits(month, 2), digits(day, 2));
        let (Some(year), Some(month), Some(day)) = numbers else {
            return Err(bad_date(text));
        };
        Date::from_ymd(
            i32::try_from(year).map_err(|_| Error::Overflow)?,
            month,
            day,
        )
    }

    /// Year, month (1 to 12) and day (from 1).
    pub fn ymd(&self) -> (i32, u32, u32) {
        let ordinal = i64::from(self.0).wrapping_add(EPOCH);
        // The mean year puts the guess within one year of the answer.
        let guess = ordinal.wrapping_mul(400) / CYCLE;
        let mut year = i32::try_from(guess).unwrap_or(LAST_YEAR).wrapping_add(1);
        if days_before_year(year) > ordinal {
            year = year.wrapping_sub(1);
        } else if days_before_year(year.wrapping_add(1)) <= ordinal {
            year = year.wrapping_add(1);
        }
        let mut left = u32::try_from(ordinal.wrapping_sub(days_before_year(year))).unwrap_or(0);
        let mut month = 1;
        while month < 12 && left >= days_in_month(year, month) {
            left = left.wrapping_sub(days_in_month(year, month));
            month = month.wrapping_add(1);
        }
        (year, month, left.wrapping_add(1))
    }

    pub fn year(&self) -> i32 {
        self.ymd().0
    }

    pub fn month(&self) -> u32 {
        self.ymd().1
    }

    pub fn day(&self) -> u32 {
        self.ymd().2
    }

    /// 1 for Monday to 7 for Sunday.
    pub fn weekday(&self) -> u32 {
        // 0001-01-01 was a Monday.
        let from_monday = i64::from(self.0).wrapping_add(EPOCH) % 7;
        u32::try_from(from_monday).unwrap_or(0).wrapping_add(1)
    }

    pub fn add_days(&self, days: i32) -> Res<Date> {
        Date::from_days(self.0.checked_add(days).ok_or(Error::Overflow)?)
    }

    /// The same day `months` later, or the last day of that month if it is shorter: 01-31 plus 1 is 02-28.
    pub fn add_months(&self, months: i32) -> Res<Date> {
        let (year, month, day) = self.ymd();
        let count = i64::from(year)
            .wrapping_mul(12)
            .wrapping_add(i64::from(month))
            .wrapping_sub(1)
            .wrapping_add(i64::from(months));
        let year = i32::try_from(count.div_euclid(12)).map_err(|_| Error::Overflow)?;
        if !(FIRST_YEAR..=LAST_YEAR).contains(&year) {
            return Err(Error::Overflow);
        }
        let month = u32::try_from(count.rem_euclid(12))
            .map_err(|_| Error::Overflow)?
            .wrapping_add(1);
        Date::from_ymd(year, month, day.min(days_in_month(year, month)))
    }

    /// Days from `earlier` to this day. Negative if `earlier` is later.
    pub fn days_since(&self, earlier: Date) -> i32 {
        self.0.wrapping_sub(earlier.0)
    }

    pub fn month_start(&self) -> Date {
        let before = i32::try_from(self.day()).unwrap_or(1).wrapping_sub(1);
        Date(self.0.wrapping_sub(before))
    }

    pub fn month_end(&self) -> Date {
        let (year, month, day) = self.ymd();
        let after = i32::try_from(days_in_month(year, month).wrapping_sub(day)).unwrap_or(0);
        Date(self.0.wrapping_add(after))
    }

    /// `2026년 12월 24일`
    pub fn korean(&self) -> String {
        let (year, month, day) = self.ymd();
        format!("{year}년 {month}월 {day}일")
    }

    /// `목`
    pub fn weekday_korean(&self) -> &'static str {
        let index = usize::try_from(self.weekday().wrapping_sub(1)).unwrap_or(0);
        WEEKDAYS.get(index).copied().unwrap_or("")
    }
}

/// `YYYY-MM-DD`
impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (year, month, day) = self.ymd();
        write!(f, "{year:04}-{month:02}-{day:02}")
    }
}

/// 0 for a month outside 1 to 12.
pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// The number in `text` if it is exactly `width` ASCII digits.
pub(crate) fn digits(text: &str, width: usize) -> Option<u32> {
    if text.len() != width || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn is_leap(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

/// Days from 0001-01-01 to the first day of `year`.
fn days_before_year(year: i32) -> i64 {
    let past = i64::from(year).wrapping_sub(1);
    past.wrapping_mul(365)
        .wrapping_add(past / 4)
        .wrapping_sub(past / 100)
        .wrapping_add(past / 400)
}

fn bad_date(text: &str) -> Error {
    Error::Invalid(format!(
        "날짜는 2026-01-31처럼 써야 합니다: {}",
        crate::text::truncate(text, 20)
    ))
}

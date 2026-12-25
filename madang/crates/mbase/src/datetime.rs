use crate::date::{Date, digits};
use crate::error::{Error, Res};
use std::fmt;

const DAY: i64 = 86_400;
/// 0001-01-02T00:00:00Z and 9999-12-31T00:00:00Z. The day left out at each end keeps every local date a valid `Date`.
const FIRST: i64 = -62_135_510_400;
const END: i64 = 253_402_214_400;
const MAX_OFFSET: i32 = 14 * 60;

/// A fixed offset from UTC in minutes. There is no daylight saving time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Zone(i32);

impl Zone {
    pub const UTC: Zone = Zone(0);
    pub const KST: Zone = Zone(540);

    /// Up to 14 hours either way.
    pub fn from_minutes(minutes: i32) -> Res<Zone> {
        if (-MAX_OFFSET..=MAX_OFFSET).contains(&minutes) {
            Ok(Zone(minutes))
        } else {
            Err(bad_zone())
        }
    }

    pub fn minutes(&self) -> i32 {
        self.0
    }

    /// Reads `Z`, `+09:00` or `-03:30`.
    pub fn parse(text: &str) -> Res<Zone> {
        if text == "Z" {
            return Ok(Zone::UTC);
        }
        let (sign, clock) = match (text.strip_prefix('+'), text.strip_prefix('-')) {
            (Some(rest), _) => (1, rest),
            (_, Some(rest)) => (-1, rest),
            _ => return Err(bad_zone()),
        };
        let seconds = seconds_of(clock)
            .filter(|_| clock.len() == 5)
            .ok_or_else(bad_zone)?;
        let minutes = i32::try_from(seconds / 60).map_err(|_| Error::Overflow)?;
        Zone::from_minutes(minutes.wrapping_mul(sign))
    }

    fn seconds(&self) -> i64 {
        i64::from(self.0).wrapping_mul(60)
    }
}

/// `+09:00`
impl fmt::Display for Zone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { '-' } else { '+' };
        let minutes = self.0.unsigned_abs();
        write!(f, "{sign}{:02}:{:02}", minutes / 60, minutes % 60)
    }
}

/// A moment in UTC, kept as seconds since 1970-01-01T00:00:00Z, from 0001-01-02 to the end of 9999-12-30.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DateTime(i64);

impl DateTime {
    pub const EPOCH: DateTime = DateTime(0);

    pub fn from_secs(secs: i64) -> Res<DateTime> {
        if (FIRST..END).contains(&secs) {
            Ok(DateTime(secs))
        } else {
            Err(Error::Overflow)
        }
    }

    /// Seconds since 1970-01-01T00:00:00Z.
    pub fn secs(&self) -> i64 {
        self.0
    }

    /// Midnight at the start of `date` in `zone`.
    pub fn start_of(date: Date, zone: Zone) -> Res<DateTime> {
        DateTime::from_secs(
            i64::from(date.days())
                .wrapping_mul(DAY)
                .wrapping_sub(zone.seconds()),
        )
    }

    /// Reads `2026-12-24T18:05`, with optional seconds, a fraction (dropped) and an offset. `zone` applies only if no offset is written.
    pub fn parse(text: &str, zone: Zone) -> Res<DateTime> {
        let (date, rest) = text.split_once('T').ok_or_else(|| bad_datetime(text))?;
        let (clock, zone) = match rest.find(['Z', '+', '-']) {
            Some(start) => (
                rest.get(..start).unwrap_or(""),
                Zone::parse(rest.get(start..).unwrap_or(""))?,
            ),
            None => (rest, zone),
        };
        let whole = match clock.split_once('.') {
            Some((whole, fraction))
                if whole.len() == 8
                    && !fraction.is_empty()
                    && fraction.bytes().all(|byte| byte.is_ascii_digit()) =>
            {
                whole
            }
            Some(_) => return Err(bad_datetime(text)),
            None => clock,
        };
        let seconds = seconds_of(whole).ok_or_else(|| bad_datetime(text))?;
        DateTime::start_of(Date::parse(date)?, zone)?.add_secs(seconds)
    }

    pub fn add_secs(&self, secs: i64) -> Res<DateTime> {
        DateTime::from_secs(self.0.checked_add(secs).ok_or(Error::Overflow)?)
    }

    /// Seconds from `earlier` to this moment. Negative if `earlier` is later.
    pub fn secs_since(&self, earlier: DateTime) -> i64 {
        self.0.wrapping_sub(earlier.0)
    }

    pub fn date_in(&self, zone: Zone) -> Date {
        self.split(zone).0
    }

    /// `2026-12-24T18:05:00`, the local time with no offset. `parse` with the same zone reads it back.
    pub fn iso_in(&self, zone: Zone) -> String {
        let (date, hour, minute, second) = self.split(zone);
        format!("{date}T{hour:02}:{minute:02}:{second:02}")
    }

    /// `2026년 12월 24일 18:05`
    pub fn korean_in(&self, zone: Zone) -> String {
        let (date, hour, minute, _) = self.split(zone);
        format!("{} {hour:02}:{minute:02}", date.korean())
    }

    fn split(&self, zone: Zone) -> (Date, i64, i64, i64) {
        let local = self.0.wrapping_add(zone.seconds());
        let days = i32::try_from(local.div_euclid(DAY)).unwrap_or(0);
        let second = local.rem_euclid(DAY);
        // FIRST and END keep the local day in range.
        let date = Date::from_days(days).unwrap_or(Date::EPOCH);
        (date, second / 3600, second / 60 % 60, second % 60)
    }
}

/// `2026-12-24T09:05:00Z`
impl fmt::Display for DateTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}Z", self.iso_in(Zone::UTC))
    }
}

/// Seconds since midnight for `HH:MM` or `HH:MM:SS`.
fn seconds_of(clock: &str) -> Option<i64> {
    let parts: Vec<&str> = clock.split(':').collect();
    let (hour, minute, second) = match parts.as_slice() {
        [hour, minute] => (digits(hour, 2)?, digits(minute, 2)?, 0),
        [hour, minute, second] => (digits(hour, 2)?, digits(minute, 2)?, digits(second, 2)?),
        _ => return None,
    };
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let minutes = hour.wrapping_mul(60).wrapping_add(minute);
    Some(i64::from(minutes.wrapping_mul(60).wrapping_add(second)))
}

fn bad_zone() -> Error {
    Error::Invalid("시간대는 -14:00부터 +14:00까지, +09:00처럼 써야 합니다.".to_string())
}

fn bad_datetime(text: &str) -> Error {
    Error::Invalid(format!(
        "날짜와 시각은 2026-01-31T09:00처럼 써야 합니다: {}",
        crate::text::truncate(text, 40)
    ))
}

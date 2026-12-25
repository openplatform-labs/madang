//! Numbers and dates as people type them: `1,000`, `₩1,000`, `2026. 12. 24.`, `12월 24일 오후 3시`. What isn't clear is
//! refused, since a wrong guess would look like a right value. Also the texts, which everybody else has to see.

use mbase::text::trim;
use mbase::{Date, DateTime, Dec, Error, Res, Zone};

const WEEKDAYS: [&str; 7] = ["월", "화", "수", "목", "금", "토", "일"];
/// A name goes into every list, picker and title that has the record.
const MAX_LINE: usize = 1_000;
const MAX_LINES: usize = 20_000;
/// Nobody types more into a search field, and each word is looked for in every record.
const MAX_SEARCH: usize = 100;
const MAX_WORDS: usize = 8;

/// A text of one line. Breaks and tabs that came with a paste become spaces.
pub fn line(text: &str) -> Res<String> {
    within(clean(text).replace(['\n', '\t'], " "), MAX_LINE)
}

/// A text of any number of lines.
pub fn lines(text: &str) -> Res<String> {
    within(clean(text), MAX_LINES)
}

/// The words of a search, as many as count.
pub fn search(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().take(MAX_WORDS).collect();
    words.join(" ").chars().take(MAX_SEARCH).collect()
}

/// Without control characters, and without the marks that turn the direction of writing: they would also turn what stands
/// behind the text, such as an amount.
fn clean(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace(['\r', '\u{2028}', '\u{2029}'], "\n")
        .chars()
        .filter(|character| match character {
            '\n' | '\t' => true,
            '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' => false,
            other => !other.is_control(),
        })
        .collect()
}

fn within(text: String, max_chars: usize) -> Res<String> {
    if text.chars().count() <= max_chars {
        return Ok(text);
    }
    let most = i64::try_from(max_chars).map_err(|_| Error::Overflow)?;
    Err(Error::Invalid(format!(
        "{}자까지 쓸 수 있습니다.",
        Dec::from_int(most)?.grouped(0)
    )))
}

pub fn number(text: &str) -> Res<Dec> {
    let text = plain(text);
    let (sign, rest) = signed(trim(&text));
    let rest = rest.strip_prefix(['₩', '￦', '\\', '$']).unwrap_or(rest);
    // `₩-1,000` is as good as `-₩1,000`.
    let (inner, rest) = signed(trim(rest));
    if !sign.is_empty() && !inner.is_empty() {
        return Err(bad_number());
    }
    let rest = trim(rest.strip_suffix('원').unwrap_or(rest));
    let (whole, fraction) = rest.split_once('.').unwrap_or((rest, ""));
    let whole = ungrouped(whole).ok_or_else(bad_number)?;
    if !is_plain(&format!("{whole}{fraction}")) {
        return Err(bad_number());
    }
    let sign = if sign == "-" || inner == "-" { "-" } else { "" };
    Dec::parse(&format!("{sign}{whole}.{fraction}"))
}

/// A date without a year is in the year of `today`.
pub fn date(text: &str, today: Date) -> Res<Date> {
    let text = plain(text);
    let text = without_weekday(trim(&text));
    let (year, month, day) = date_parts(text, today).ok_or_else(bad_date)?;
    Date::from_ymd(year, month, day).map_err(|_| bad_date())
}

/// Without a time of day it is midnight.
pub fn datetime(text: &str, zone: Zone, today: Date) -> Res<DateTime> {
    if let Ok(time) = DateTime::parse(trim(text), zone) {
        return Ok(time);
    }
    let text = plain(text);
    let text = trim(&text);
    let start = clock_start(text).unwrap_or(text.len());
    let (day, clock) = text.split_at_checked(start).ok_or_else(bad_time)?;
    let day = trim(day);
    let day = date(day.strip_suffix('T').unwrap_or(day), today).map_err(|_| bad_time())?;
    let seconds = seconds(trim(clock)).ok_or_else(bad_time)?;
    DateTime::start_of(day, zone)?.add_secs(seconds)
}

/// The number of something that is counted in whole pieces.
pub fn whole(number: Dec) -> Res<i64> {
    let refused = || Error::Invalid("소수점 없이 입력하십시오.".to_string());
    if number.round_digits(0)? != number {
        return Err(refused());
    }
    number.to_string().parse().map_err(|_| refused())
}

/// With the digits and signs of a Korean keyboard in full width as plain ones.
fn plain(text: &str) -> String {
    text.chars()
        .map(|character| match character {
            '\u{FF01}'..='\u{FF5E}' => {
                char::from_u32(u32::from(character).saturating_sub(0xFEE0)).unwrap_or(character)
            }
            '\u{2212}' | '\u{2013}' | '\u{2014}' => '-',
            '\u{3000}' | '\u{A0}' => ' ',
            other => other,
        })
        .collect()
}

fn signed(text: &str) -> (&str, &str) {
    text.split_at_checked(1)
        .filter(|(sign, _)| matches!(*sign, "-" | "+"))
        .unwrap_or(("", text))
}

/// `1,000` as `1000`. A comma that doesn't stand before three digits may be meant as a point.
fn ungrouped(text: &str) -> Option<String> {
    let mut groups = text.split(',');
    let first = groups.next().unwrap_or("");
    let mut whole = first.to_string();
    for group in groups {
        if group.len() != 3 || first.is_empty() || first.len() > 3 {
            return None;
        }
        whole.push_str(group);
    }
    Some(whole)
}

/// `2026년 12월 24일 (목)` without the day of the week.
fn without_weekday(text: &str) -> &str {
    let Some((day, name)) = text
        .strip_suffix(')')
        .and_then(|text| text.rsplit_once('('))
    else {
        return text;
    };
    let name = name.strip_suffix("요일").unwrap_or(name);
    if WEEKDAYS.contains(&name) {
        trim(day)
    } else {
        text
    }
}

fn date_parts(text: &str, today: Date) -> Option<(i32, u32, u32)> {
    if is_plain(text) {
        let (rest, day) = text.split_at_checked(text.len().checked_sub(2)?)?;
        let (year, month) = rest.split_at_checked(rest.len().checked_sub(2)?)?;
        let year = if year.is_empty() {
            today.year()
        } else {
            full_year(year)?
        };
        return Some((year, month.parse().ok()?, day.parse().ok()?));
    }
    let parts: Vec<&str> = text
        .trim_end_matches(['일', '.'])
        .split(['-', '.', '/', '년', '월'])
        .map(|part| part.trim())
        .collect();
    let small = |part: &str| {
        (1..=2)
            .contains(&part.len())
            .then(|| digits(part))
            .flatten()
    };
    match parts.as_slice() {
        [month, day] => Some((today.year(), small(month)?, small(day)?)),
        [year, month, day] => Some((full_year(year)?, small(month)?, small(day)?)),
        _ => None,
    }
}

fn full_year(text: &str) -> Option<i32> {
    let year = i32::try_from(digits(text)?).ok()?;
    match text.len() {
        4 => Some(year),
        2 => year.checked_add(2000),
        _ => None,
    }
}

fn is_plain(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

fn digits(text: &str) -> Option<u32> {
    is_plain(text).then(|| text.parse().ok()).flatten()
}

/// Where the time of day begins.
fn clock_start(text: &str) -> Option<usize> {
    if let Some(half) = text.find("오전").or_else(|| text.find("오후")) {
        return Some(half);
    }
    let mark = text.find(':').or_else(|| text.find('시'))?;
    let before = text.get(..mark)?.trim_end();
    let digits = before.trim_end_matches(|character: char| character.is_ascii_digit());
    Some(digits.len())
}

/// The seconds since midnight for `18:05`, `18:05:30`, `오후 6시 5분` or nothing.
fn seconds(clock: &str) -> Option<i64> {
    if clock.is_empty() {
        return Some(0);
    }
    let (half, clock) = match clock.strip_prefix("오전") {
        Some(rest) => (Some(0), rest),
        None => match clock.strip_prefix("오후") {
            Some(rest) => (Some(12), rest),
            None => (None, clock),
        },
    };
    let clock = clock.replace(['시', '분'], ":").replace('초', "");
    let clock = trim(&clock);
    let mut parts = clock.strip_suffix(':').unwrap_or(clock).split(':');
    let hour = digits(parts.next()?.trim())?;
    let mut rest = |limit: u32| match parts.next() {
        Some(part) if part.trim().is_empty() => None,
        Some(part) => digits(part.trim()).filter(|value| *value < limit),
        None => Some(0),
    };
    let (minute, second) = (rest(60)?, rest(60)?);
    if parts.next().is_some() {
        return None;
    }
    let hour = match half {
        Some(half) if (1..=12).contains(&hour) => hour.checked_rem(12)?.checked_add(half)?,
        None if hour < 24 => hour,
        _ => return None,
    };
    let minutes = hour.checked_mul(60)?.checked_add(minute)?;
    Some(i64::from(minutes.checked_mul(60)?.checked_add(second)?))
}

fn bad_number() -> Error {
    Error::Invalid("숫자로 입력하십시오. 예: 1,000".to_string())
}

fn bad_date() -> Error {
    Error::Invalid("날짜로 입력하십시오. 예: 2026-12-24".to_string())
}

fn bad_time() -> Error {
    Error::Invalid("날짜와 시각으로 입력하십시오. 예: 2026-12-24 18:05".to_string())
}

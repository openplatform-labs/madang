use mbase::{DateTime, Zone};

const DAYS: &[&str] = &["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const MONTHS: &[&str] = &[
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// `Thu, 24 Dec 2026 09:05:00 GMT`
pub fn http_date(at: DateTime) -> String {
    let date = at.date_in(Zone::UTC);
    let (year, month, day) = date.ymd();
    let iso = at.iso_in(Zone::UTC);
    let time = iso.split_once('T').map_or("00:00:00", |(_, time)| time);
    let weekday = name(DAYS, date.weekday());
    let month = name(MONTHS, month);
    format!("{weekday}, {day:02} {month} {year:04} {time} GMT")
}

/// `number` counts from 1.
fn name(names: &[&'static str], number: u32) -> &'static str {
    let index = usize::try_from(number)
        .ok()
        .and_then(|number| number.checked_sub(1));
    index
        .and_then(|index| names.get(index))
        .copied()
        .unwrap_or("")
}

use mbase::date::days_in_month;
use mbase::{Date, DateTime, Error, Zone};

#[cfg(test)]
fn date(text: &str) -> Date {
    Date::parse(text).unwrap()
}

#[cfg(test)]
fn time(text: &str) -> DateTime {
    DateTime::parse(text, Zone::KST).unwrap()
}

/// Walks the whole calendar day by day with a calendar of its own.
#[test]
fn every_day_from_year_1_to_9999_is_right() {
    let (mut year, mut month, mut day, mut weekday) = (1, 1, 1, 1);
    let mut days = -719_162;
    while year < 10_000 {
        let date = Date::from_days(days).unwrap();
        assert_eq!(
            (date.ymd(), date.weekday()),
            ((year, month, day), weekday),
            "{days}"
        );
        assert_eq!(Date::from_ymd(year, month, day), Ok(date));
        let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
        let last = [
            31,
            if leap { 29 } else { 28 },
            31,
            30,
            31,
            30,
            31,
            31,
            30,
            31,
            30,
            31,
        ][month as usize - 1];
        days += 1;
        day += 1;
        weekday = weekday % 7 + 1;
        if day > last {
            (month, day) = (month + 1, 1);
        }
        if month > 12 {
            (year, month) = (year + 1, 1);
        }
    }
    assert_eq!(Date::from_days(days), Err(Error::Overflow));
    assert_eq!(Date::from_days(-719_163), Err(Error::Overflow));
    assert_eq!(Date::from_days(i32::MIN), Err(Error::Overflow));
}

#[test]
fn date_parse_takes_only_the_full_form() {
    assert_eq!(date("1970-01-01").days(), 0);
    assert_eq!(date("0001-01-01").to_string(), "0001-01-01");
    for text in [
        "",
        "2026-1-31",
        "2026-02-29",
        "2026-13-01",
        "2026-00-10",
        "2026-01-00",
        "2026-04-31",
        "0000-01-01",
        "20260131",
        "2026/01/31",
        "2026-01-31 ",
        "-2026-01-31",
        "+026-01-31",
        "2026-01-31-01",
        "２０２６-01-31",
    ] {
        assert!(
            matches!(Date::parse(text), Err(Error::Invalid(_))),
            "{text}"
        );
    }
    assert!(date("2024-02-29") < date("2024-03-01"));
}

#[test]
fn adding_months_stops_at_the_end_of_a_month() {
    for (start, months, expected) in [
        ("2026-01-31", 1, "2026-02-28"),
        ("2024-01-31", 1, "2024-02-29"),
        ("2026-01-31", 2, "2026-03-31"),
        ("2026-03-31", -1, "2026-02-28"),
        ("2024-02-29", 12, "2025-02-28"),
        ("2024-02-29", 48, "2028-02-29"),
        ("2026-12-24", 1, "2027-01-24"),
        ("2026-01-15", -1, "2025-12-15"),
        ("2026-05-10", 0, "2026-05-10"),
    ] {
        assert_eq!(
            date(start).add_months(months).unwrap().to_string(),
            expected,
            "{start} {months}"
        );
    }
    assert_eq!(date("9999-12-01").add_months(1), Err(Error::Overflow));
    assert_eq!(date("0001-01-01").add_months(-1), Err(Error::Overflow));
    assert_eq!(
        date("2026-01-01").add_months(i32::MAX),
        Err(Error::Overflow)
    );
    assert_eq!(
        date("2026-01-01").add_months(i32::MIN),
        Err(Error::Overflow)
    );
}

#[test]
fn days_and_month_edges() {
    assert_eq!(date("2026-12-31").add_days(1).unwrap(), date("2027-01-01"));
    assert_eq!(date("2027-01-01").days_since(date("2026-01-01")), 365);
    assert_eq!(date("2026-01-01").days_since(date("2027-01-01")), -365);
    assert_eq!(date("9999-12-31").add_days(1), Err(Error::Overflow));
    assert_eq!(date("2026-01-01").add_days(i32::MAX), Err(Error::Overflow));
    assert_eq!(date("2024-02-10").month_start(), date("2024-02-01"));
    assert_eq!(date("2024-02-10").month_end(), date("2024-02-29"));
    assert_eq!(date("9999-12-05").month_end(), date("9999-12-31"));
    assert_eq!(
        (
            days_in_month(1900, 2),
            days_in_month(2000, 2),
            days_in_month(2026, 13)
        ),
        (28, 29, 0)
    );
}

#[test]
fn korean_text() {
    let day = date("2026-12-04");
    assert_eq!(day.korean(), "2026년 12월 4일");
    assert_eq!(day.weekday_korean(), "금");
    assert_eq!(date("2026-12-06").weekday_korean(), "일");
    assert_eq!(
        time("2026-12-24T18:05").korean_in(Zone::KST),
        "2026년 12월 24일 18:05"
    );
}

#[test]
fn a_moment_belongs_to_the_local_day() {
    let late = time("2026-12-24T23:30:00Z");
    assert_eq!(late.date_in(Zone::KST), date("2026-12-25"));
    assert_eq!(late.date_in(Zone::UTC), date("2026-12-24"));
    assert_eq!(late.iso_in(Zone::KST), "2026-12-25T08:30:00");
    assert_eq!(
        DateTime::start_of(date("2026-12-25"), Zone::KST)
            .unwrap()
            .to_string(),
        "2026-12-24T15:00:00Z"
    );
    assert_eq!(
        DateTime::from_secs(-1).unwrap().to_string(),
        "1969-12-31T23:59:59Z"
    );
}

#[test]
fn datetime_parse_uses_the_zone_only_without_an_offset() {
    assert_eq!(time("2026-12-24T18:05"), time("2026-12-24T09:05:00Z"));
    assert_eq!(
        time("2026-12-24T18:05:07"),
        time("2026-12-24T18:05:07+09:00")
    );
    assert_eq!(
        time("2026-12-24T05:35:00.123-03:30"),
        time("2026-12-24T09:05:00Z")
    );
    assert_eq!(time("1970-01-01T00:00:00Z"), DateTime::EPOCH);
    let moment = time("2026-12-24T18:05:07");
    assert_eq!(time(&moment.iso_in(Zone::KST)), moment);
    assert_eq!(DateTime::parse(&moment.to_string(), Zone::KST), Ok(moment));
    for text in [
        "",
        "2026-12-24",
        "2026-12-24 18:05",
        "2026-12-24T",
        "2026-12-24T24:00",
        "2026-12-24T18:60",
        "2026-12-24T18:05:60",
        "2026-12-24T18",
        "2026-12-24T18:5",
        "2026-12-24T18:05Zx",
        "2026-12-24T18:05+9",
        "2026-12-24T18:05+15:00",
        "2026-12-24T18:05:00.",
        "2026-12-24T18:05.5",
        "2026-12-24T18:05+09:00:00",
        "2026-02-30T18:05",
    ] {
        assert!(
            matches!(DateTime::parse(text, Zone::KST), Err(Error::Invalid(_))),
            "{text}"
        );
    }
}

#[test]
fn the_ends_of_time_keep_every_local_date_valid() {
    let first = DateTime::from_secs(-62_135_510_400).unwrap();
    let last = DateTime::from_secs(253_402_214_399).unwrap();
    let (west, east) = (
        Zone::from_minutes(-840).unwrap(),
        Zone::from_minutes(840).unwrap(),
    );
    assert_eq!(first.iso_in(west), "0001-01-01T10:00:00");
    assert_eq!(last.iso_in(east), "9999-12-31T13:59:59");
    assert_eq!(last.add_secs(1), Err(Error::Overflow));
    assert_eq!(first.add_secs(-1), Err(Error::Overflow));
    assert_eq!(last.add_secs(i64::MAX), Err(Error::Overflow));
    assert_eq!(
        DateTime::start_of(date("0001-01-01"), Zone::KST),
        Err(Error::Overflow)
    );
    assert_eq!(first.secs_since(last), -315_537_724_799);
}

#[test]
fn zones() {
    for text in ["+09:00", "-03:30", "+00:00", "-14:00", "+05:45"] {
        assert_eq!(Zone::parse(text).unwrap().to_string(), text);
    }
    assert_eq!(Zone::parse("Z"), Ok(Zone::UTC));
    assert_eq!(Zone::parse("-03:30").unwrap().minutes(), -210);
    for text in [
        "",
        "09:00",
        "+9:00",
        "+0900",
        "+14:01",
        "+09:60",
        "+09:00:00",
        "KST",
    ] {
        assert!(
            matches!(Zone::parse(text), Err(Error::Invalid(_))),
            "{text}"
        );
    }
    assert!(Zone::from_minutes(841).is_err());
}

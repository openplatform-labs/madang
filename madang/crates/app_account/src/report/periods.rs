//! The periods that books are read by: their names, the ones before and after, and the buttons for them.

use super::*;

/// From its first to its last day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Span {
    pub since: Date,
    pub until: Date,
}

impl Span {
    /// So many whole months.
    fn months(since: Date, count: i32) -> Res<Span> {
        let until = since.add_months(count)?.add_days(-1)?;
        Ok(Span { since, until })
    }

    pub fn condition(&self) -> Domain {
        field("date")
            .ge(self.since)
            .and(field("date").le(self.until))
    }

    /// "2026년 12월", "2026년 4분기" or "2026년". `None` for any other days.
    pub fn name(&self) -> Option<String> {
        let year = self.since.year();
        let is_whole =
            self.since == self.since.month_start() && self.until == self.until.month_end();
        if !is_whole || self.until.year() != year {
            return None;
        }
        match (self.since.month(), self.until.month()) {
            (1, 12) => Some(format!("{year}년")),
            (first, last) if first == last => Some(month_name(self.since)),
            (first, last) if first % 3 == 1 && last == first.saturating_add(2) => {
                Some(format!("{year}년 {}분기", quarter(first)))
            }
            _ => None,
        }
    }

    /// Its name or its days.
    pub fn text(&self) -> String {
        let days = || format!("{} ~ {}", self.since, self.until);
        self.name().unwrap_or_else(days)
    }

    /// From the first of a month, the same days so many months before. Otherwise just as many days before.
    pub fn before(&self) -> Res<Span> {
        match self.count()? {
            Some(months) => self.moved(months.saturating_neg()),
            None => {
                let until = self.since.add_days(-1)?;
                let days = self.until.days_since(self.since);
                let since = until.add_days(days.saturating_neg())?;
                Ok(Span { since, until })
            }
        }
    }

    pub fn after(&self) -> Res<Span> {
        match self.count()? {
            Some(months) => self.moved(months),
            None => {
                let since = self.until.add_days(1)?;
                let until = since.add_days(self.until.days_since(self.since))?;
                Ok(Span { since, until })
            }
        }
    }

    /// The same days so many months later. The last day of a month stays the last one.
    pub fn moved(&self, months: i32) -> Res<Span> {
        let until = self.until.add_months(months)?;
        let is_whole = self.until == self.until.month_end();
        Ok(Span {
            since: self.since.add_months(months)?,
            until: if is_whole { until.month_end() } else { until },
        })
    }

    /// How many months it takes up, if it begins with one.
    fn count(&self) -> Res<Option<i32>> {
        if self.since != self.since.month_start() {
            return Ok(None);
        }
        let mut months = 1i32;
        while self.since.add_months(months)? <= self.until {
            months = months.saturating_add(1);
        }
        Ok(Some(months))
    }

    /// Cut where a new month, quarter or year of the calendar begins.
    pub fn pieces(&self, months: i32) -> Res<Vec<Span>> {
        let mut found = Vec::new();
        let mut since = self.since;
        while since <= self.until {
            let first = match months {
                12 => Date::from_ymd(since.year(), 1, 1)?,
                3 => quarter_start(since)?,
                _ => since.month_start(),
            };
            let until = Span::months(first, months)?.until.min(self.until);
            found.push(Span { since, until });
            since = until.add_days(1)?;
        }
        Ok(found)
    }

    fn shortcut(&self, label: &str) -> Shortcut {
        let days = vec![
            ("since", self.since.to_string()),
            ("until", self.until.to_string()),
        ];
        Shortcut::new(label, days)
    }
}

pub(super) fn month_name(date: Date) -> String {
    format!("{}년 {}월", date.year(), date.month())
}

fn quarter(month: u32) -> u32 {
    month.saturating_add(2) / 3
}

pub(super) fn quarter_start(date: Date) -> Res<Date> {
    let back = date.month().saturating_sub(1) % 3;
    Date::from_ymd(date.year(), date.month().saturating_sub(back), 1)
}

fn year_of(tx: &mut Tx, date: Date) -> Res<Span> {
    let since = match tx.company() {
        Some(company) => settings::fiscal_start(tx, company, date)?,
        None => Date::from_ymd(date.year(), 1, 1)?,
    };
    Span::months(since, 12)
}

/// How people call this year of the books and the one before.
fn year_names(year: Span) -> (&'static str, &'static str) {
    if year.since.month() == 1 {
        ("올해", "지난해")
    } else {
        ("이번 회계연도", "지난 회계연도")
    }
}

/// The buttons of a report with `since` and `until`.
pub fn spans(tx: &mut Tx, params: &Vals) -> Res<Shortcuts> {
    let today = tx.today();
    let month = Span::months(today.month_start(), 1)?;
    let quarter = Span::months(quarter_start(today)?, 3)?;
    let year = year_of(tx, today)?;
    let (this_year, last_year) = year_names(year);
    let named = [
        ("이번 달", month),
        ("지난달", month.before()?),
        ("이번 분기", quarter),
        ("지난 분기", quarter.before()?),
        (this_year, year),
        (last_year, year.before()?),
    ];
    let shown = match (date_of(params, "since"), date_of(params, "until")) {
        (Some(since), Some(until)) if since <= until => Some(Span { since, until }),
        _ => None,
    };
    let step = |found: Option<Span>| found.map(|span| span.shortcut(&span.text()));
    // Nobody reads books of days that are still to come.
    let after = shown.and_then(|span| span.after().ok());
    Ok(Shortcuts {
        before: step(shown.and_then(|span| span.before().ok())),
        choices: named
            .iter()
            .map(|(label, span)| span.shortcut(label))
            .collect(),
        after: step(after.filter(|span| span.since <= today)),
    })
}

/// For a report with the day `on`.
pub(super) fn days_on(tx: &mut Tx, params: &Vals) -> Res<Shortcuts> {
    days(tx, params, "on")
}

/// For a report with the day `until` and no first one.
pub(super) fn days_until(tx: &mut Tx, params: &Vals) -> Res<Shortcuts> {
    days(tx, params, "until")
}

/// Today and the last days of months, since that is when balances are looked at.
fn days(tx: &mut Tx, params: &Vals, name: &str) -> Res<Shortcuts> {
    let today = tx.today();
    let year = year_of(tx, today)?;
    let (_, last_year) = year_names(year);
    let shortcut = |label: &str, day: Date| Shortcut::new(label, vec![(name, day.to_string())]);
    let ends = [
        (format!("{last_year} 말"), year.since),
        ("지난 분기 말".to_string(), quarter_start(today)?),
        ("지난달 말".to_string(), today.month_start()),
    ];
    let mut choices = Vec::new();
    let mut known = Vec::new();
    for (label, next) in ends {
        // In January all three are the same day.
        if !known.contains(&next) {
            known.push(next);
            choices.push(shortcut(&label, next.add_days(-1)?));
        }
    }
    choices.push(shortcut("오늘", today));
    choices.reverse();
    let shown = date_of(params, name).unwrap_or(today);
    let before = shown.month_start().add_days(-1).ok();
    let after = if shown == shown.month_end() {
        shown.add_days(1).map(|day| day.month_end()).ok()
    } else {
        Some(shown.month_end())
    };
    let after = after.map(|day| day.min(today)).filter(|day| *day > shown);
    Ok(Shortcuts {
        before: before.map(|day| shortcut(&day.korean(), day)),
        choices,
        after: after.map(|day| shortcut(&day.korean(), day)),
    })
}

/// The last day of this year of the books, so that a report begins with all of it.
pub(super) fn year_end(tx: &mut Tx) -> Res<Input> {
    let today = tx.today();
    Ok(year_of(tx, today)?.until.into())
}

pub(super) fn quarter_end(tx: &mut Tx) -> Res<Input> {
    let since = quarter_start(tx.today())?;
    Ok(Span::months(since, 3)?.until.into())
}

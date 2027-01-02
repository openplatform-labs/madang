use super::inside::{Cursor, owned};
use super::param::Param;
use crate::a2ui::{ChartKind, Tone};
use mbase::{Date, Dec, Res};
use mkernel::{Outcome, Tx, Vals};

/// A table that a function computes, such as a trial balance.
#[derive(Debug, Clone)]
pub struct ReportView {
    /// `report/<key>` is its address.
    pub key: String,
    pub title: String,
    pub stage: String,
    pub groups: Vec<String>,
    pub note: String,
    pub params: Vec<Param>,
    /// See `shortcuts`.
    pub shortcuts: Option<ShortcutFn>,
    pub run: ReportFn,
    pub(super) cursor: Cursor,
    pub(super) problems: Vec<String>,
}

/// Runs with the rights of the user. Every param has a value here, or `Null` if the user left it empty.
pub type ReportFn = fn(&mut Tx, &Vals) -> Res<Report>;

/// The buttons below the params of a report, for the answers that it has now.
pub type ShortcutFn = fn(&mut Tx, &Vals) -> Res<Shortcuts>;

/// Answers that one press gives, such as the first and the last day of "지난달".
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shortcut {
    pub label: String,
    /// By the names of the params, as text: `2026-12-24`, an option, an id. The other answers stay.
    pub answers: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shortcuts {
    /// One step back, such as the month before the one that is shown. The label is for those who can't see the arrow.
    pub before: Option<Shortcut>,
    pub choices: Vec<Shortcut>,
    pub after: Option<Shortcut>,
}

/// What a report found.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub columns: Vec<ReportColumn>,
    pub rows: Vec<ReportRow>,
    /// The last line, with as many cells as there are columns. Amounts of several currencies need one cell each, as
    /// `ReportCell::Amounts`.
    pub totals: Vec<ReportCell>,
    pub chart: Option<ReportChart>,
    /// A line above the table, such as the day that the figures are from.
    pub note: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReportColumn {
    pub label: String,
    pub kind: ReportColumnKind,
    pub hides_narrow: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportColumnKind {
    Text,
    Number { digits: usize },
    Money,
    Date,
    Badge,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReportRow {
    pub cells: Vec<ReportCell>,
    pub tone: Option<Tone>,
    /// What a press on the row shows: `Outcome::Open` or `Outcome::OpenList`.
    pub opens: Option<Outcome>,
    /// What a press on one of its cells shows instead, by the number of the column.
    pub cells_open: Vec<(usize, Outcome)>,
    /// The address of a screen that a press on one of its cells shows instead.
    pub cells_lead: Vec<(usize, String)>,
    /// The address of a screen that a press shows instead, such as this report for a shorter period.
    pub leads_to: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ReportCell {
    Blank,
    Text(String),
    Number(Dec),
    /// With the id of the currency.
    Money(Dec, i64),
    /// Totals in several currencies, side by side.
    Amounts(Vec<super::home::Amount>),
    Date(Date),
    Badge(String, Tone),
}

/// A chart above the table, made of its columns.
#[derive(Debug, Clone, PartialEq)]
pub struct ReportChart {
    pub kind: ChartKind,
    pub title: String,
    /// The number of the column with the names, from 0.
    pub names: usize,
    /// The numbers of the columns with the values.
    pub values: Vec<usize>,
}

impl ReportView {
    pub fn new(key: &str, title: &str, run: ReportFn) -> ReportView {
        ReportView {
            key: key.to_string(),
            title: title.to_string(),
            stage: String::new(),
            groups: Vec::new(),
            note: String::new(),
            params: Vec::new(),
            shortcuts: None,
            run,
            cursor: Cursor::default(),
            problems: Vec::new(),
        }
    }

    pub fn stage(mut self, stage: &str) -> ReportView {
        self.stage = stage.to_string();
        self
    }

    /// Only these groups see the report. The function still reads with the rights of the user.
    pub fn groups(mut self, groups: &[&str]) -> ReportView {
        self.groups = owned(groups);
        self
    }

    pub fn note(mut self, note: &str) -> ReportView {
        self.note = note.to_string();
        self
    }

    pub fn after(mut self, name: &str) -> ReportView {
        self.problems.extend(self.cursor.go(name));
        self
    }

    pub fn param(mut self, param: Param) -> ReportView {
        self.cursor.insert(&mut self.params, param);
        self
    }

    /// Buttons that give several answers at once, for a report that is read period by period.
    pub fn shortcuts(mut self, find: ShortcutFn) -> ReportView {
        self.shortcuts = Some(find);
        self
    }
}

impl Shortcut {
    pub fn new(label: &str, answers: Vec<(&str, String)>) -> Shortcut {
        Shortcut {
            label: label.to_string(),
            answers: answers
                .into_iter()
                .map(|(name, answer)| (name.to_string(), answer))
                .collect(),
        }
    }
}

impl Report {
    pub fn new(columns: Vec<ReportColumn>) -> Report {
        Report {
            columns,
            rows: Vec::new(),
            totals: Vec::new(),
            chart: None,
            note: String::new(),
        }
    }

    pub fn row(&mut self, row: ReportRow) {
        self.rows.push(row);
    }
}

impl ReportColumn {
    fn new(label: &str, kind: ReportColumnKind) -> ReportColumn {
        ReportColumn {
            label: label.to_string(),
            kind,
            hides_narrow: false,
        }
    }

    pub fn text(label: &str) -> ReportColumn {
        ReportColumn::new(label, ReportColumnKind::Text)
    }

    /// Two digits after the point, unless `digits` says otherwise.
    pub fn number(label: &str) -> ReportColumn {
        ReportColumn::new(label, ReportColumnKind::Number { digits: 2 })
    }

    pub fn money(label: &str) -> ReportColumn {
        ReportColumn::new(label, ReportColumnKind::Money)
    }

    pub fn date(label: &str) -> ReportColumn {
        ReportColumn::new(label, ReportColumnKind::Date)
    }

    pub fn badge(label: &str) -> ReportColumn {
        ReportColumn::new(label, ReportColumnKind::Badge)
    }

    /// For a column of numbers.
    pub fn digits(mut self, digits: usize) -> ReportColumn {
        self.kind = ReportColumnKind::Number { digits };
        self
    }

    /// Not for a figure that a sum of the report contains: a sum that does not add up is worse than a table to scroll.
    pub fn hide_narrow(mut self) -> ReportColumn {
        self.hides_narrow = true;
        self
    }
}

impl ReportRow {
    pub fn new(cells: Vec<ReportCell>) -> ReportRow {
        ReportRow {
            cells,
            tone: None,
            opens: None,
            cells_open: Vec::new(),
            cells_lead: Vec::new(),
            leads_to: String::new(),
        }
    }

    pub fn tone(mut self, tone: Tone) -> ReportRow {
        self.tone = Some(tone);
        self
    }

    pub fn opens(mut self, outcome: Outcome) -> ReportRow {
        self.opens = Some(outcome);
        self
    }

    pub fn cell_opens(mut self, column: usize, outcome: Outcome) -> ReportRow {
        self.cells_open.push((column, outcome));
        self
    }

    pub fn leads_to(mut self, location: &str) -> ReportRow {
        self.leads_to = location.to_string();
        self
    }

    /// For a figure that another report takes apart, such as this one for a part of the company.
    pub fn cell_leads_to(mut self, column: usize, location: &str) -> ReportRow {
        self.cells_lead.push((column, location.to_string()));
        self
    }

    /// Whether a press on it does anything.
    pub fn is_open(&self) -> bool {
        self.opens.is_some()
            || !self.cells_open.is_empty()
            || !self.cells_lead.is_empty()
            || !self.leads_to.is_empty()
    }
}

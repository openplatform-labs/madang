//! A report as a table and a chart.

use crate::a2ui::{
    BadgeValue, Cell, CellKind, ChartCategory, ChartData, ChartSeries, Named, TableColumn, TableRow,
};
use crate::format;
use crate::views::{Report, ReportCell, ReportColumnKind, ReportRow};
use mbase::{Dec, Res, crypto};
use mkernel::{Outcome, Tx};

/// The browser has colors for five.
const MAX_SERIES: usize = 5;
/// The chart shows the first rows.
pub const MAX_CATEGORIES: usize = 60;

/// The fields of the columns are `c0`, `c1` and so on.
pub fn columns(report: &Report) -> Vec<TableColumn> {
    let mut columns = Vec::new();
    for (place, column) in report.columns.iter().enumerate() {
        columns.push(TableColumn {
            field: name(place),
            label: column.label.clone(),
            kind: match column.kind {
                ReportColumnKind::Text => CellKind::Text,
                ReportColumnKind::Number { .. } => CellKind::Number,
                ReportColumnKind::Money => CellKind::Money,
                ReportColumnKind::Date => CellKind::Date,
                ReportColumnKind::Badge => CellKind::Badge,
            },
            sortable: false,
            hide_narrow: column.hides_narrow,
            unit_of: String::new(),
        });
    }
    columns
}

fn name(place: usize) -> String {
    format!("c{place}")
}

/// The currency of all amounts, if it is one. The note names it once, so that the table shows nothing but figures.
pub fn unit(report: &Report) -> Option<i64> {
    let mut found = None;
    let rows = report.rows.iter().map(|row| &row.cells);
    for cell in rows.chain([&report.totals]).flatten() {
        let currencies: Vec<i64> = match cell {
            ReportCell::Money(_, currency) => vec![*currency],
            ReportCell::Amounts(amounts) => amounts.iter().map(|it| it.currency).collect(),
            _ => Vec::new(),
        };
        for currency in currencies {
            if found.is_some_and(|known| known != currency) {
                return None;
            }
            found = Some(currency);
        }
    }
    found
}

pub fn rows(tx: &mut Tx, report: &Report, limit: usize) -> Res<Vec<TableRow>> {
    let unit = unit(report);
    let mut rows = Vec::new();
    for (number, row) in report.rows.iter().take(limit).enumerate() {
        let mut cells = Vec::new();
        for (place, column) in report.columns.iter().enumerate() {
            let cell = row.cells.get(place).unwrap_or(&ReportCell::Blank);
            let is_badge = column.kind == ReportColumnKind::Badge;
            let text = text(tx, column.kind, cell, unit)?;
            let shown = match cell {
                ReportCell::Badge(_, tone) if is_badge => {
                    Cell::Badges(vec![BadgeValue { text, tone: *tone }])
                }
                _ if is_badge => Cell::Badges(Vec::new()),
                _ => Cell::Text(text),
            };
            cells.push((name(place), shown));
        }
        rows.push(TableRow {
            id: row_id(number, row),
            cells: Named(cells),
            tone: row.tone,
        });
    }
    Ok(rows)
}

/// The number of the row and a mark of what it opens. The report may have other rows when somebody presses this one.
fn row_id(number: usize, row: &ReportRow) -> String {
    if !row.is_open() {
        return number.to_string();
    }
    let opens = format!(
        "{:?} {:?} {:?} {}",
        row.opens, row.cells_open, row.cells_lead, row.leads_to
    );
    let mark = crypto::to_hex(&crypto::sha256(opens.as_bytes()));
    let mark: String = mark.chars().take(16).collect();
    format!("{number}-{mark}")
}

/// What a press leads to.
pub enum Opened {
    Outcome(Outcome),
    /// An address.
    Screen(String),
}

/// What this cell of the row with this id opens, wherever the row stands now.
pub fn opened(report: Report, id: &str, cell: &str) -> Option<Opened> {
    let (_, wanted) = id.split_once('-')?;
    for (number, row) in report.rows.into_iter().enumerate() {
        let found = row_id(number, &row);
        if found
            .split_once('-')
            .is_some_and(|(_, mark)| mark == wanted)
        {
            let mut leads = row.cells_lead.into_iter();
            if let Some((_, location)) = leads.find(|(place, _)| name(*place) == cell) {
                return Some(Opened::Screen(location));
            }
            let own = row.cells_open.into_iter();
            let mut own = own.filter(|(place, _)| name(*place) == cell);
            return match own.next() {
                Some((_, outcome)) => Some(Opened::Outcome(outcome)),
                None if !row.leads_to.is_empty() => Some(Opened::Screen(row.leads_to)),
                None => row.opens.map(Opened::Outcome),
            };
        }
    }
    None
}

pub fn totals(tx: &mut Tx, report: &Report) -> Res<Named<String>> {
    let unit = unit(report);
    let mut totals = Vec::new();
    for (place, (column, cell)) in report.columns.iter().zip(&report.totals).enumerate() {
        totals.push((name(place), text(tx, column.kind, cell, unit)?));
    }
    Ok(Named(totals))
}

/// Amounts in `unit` go without their symbol.
fn text(
    tx: &mut Tx,
    column: ReportColumnKind,
    cell: &ReportCell,
    unit: Option<i64>,
) -> Res<String> {
    Ok(match cell {
        ReportCell::Blank => String::new(),
        ReportCell::Text(text) | ReportCell::Badge(text, _) => text.clone(),
        ReportCell::Number(number) => match column {
            ReportColumnKind::Number { digits } => number.grouped(digits),
            _ => number.to_string(),
        },
        ReportCell::Money(value, currency) if unit.is_some() => {
            format::figure(tx, format::CURRENCY, *currency, *value)?
        }
        ReportCell::Money(value, currency) => {
            format::money(tx, format::CURRENCY, *currency, *value)?
        }
        ReportCell::Amounts(amounts) => match (unit, amounts.as_slice()) {
            (Some(_), [one]) => format::figure(tx, format::CURRENCY, one.currency, one.value)?,
            _ => format::amounts(tx, amounts)?,
        },
        ReportCell::Date(date) => date.to_string(),
    })
}

/// Each column of values is a series, and in a column of amounts each currency is one.
pub fn chart(tx: &mut Tx, report: &Report) -> Res<Option<ChartData>> {
    let Some(chart) = &report.chart else {
        return Ok(None);
    };
    let mut data = ChartData::default();
    for (number, row) in report.rows.iter().take(MAX_CATEGORIES).enumerate() {
        let cell = row.cells.get(chart.names).unwrap_or(&ReportCell::Blank);
        data.categories.push(ChartCategory {
            id: number.to_string(),
            label: text(tx, ReportColumnKind::Text, cell, None)?,
        });
    }
    for place in &chart.values {
        let Some(column) = report.columns.get(*place) else {
            continue;
        };
        let cells = report
            .rows
            .iter()
            .take(MAX_CATEGORIES)
            .map(|row| row.cells.get(*place).unwrap_or(&ReportCell::Blank));
        let mut currencies: Vec<Option<i64>> = Vec::new();
        for cell in cells.clone() {
            if let Some((_, currency)) = number(cell)
                && !currencies.contains(&currency)
            {
                currencies.push(currency);
            }
        }
        for currency in &currencies {
            let mut label = column.label.clone();
            if let (Some(currency), true) = (*currency, currencies.len() > 1) {
                let currency = tx.sudo(|tx| tx.label(format::CURRENCY, currency))?;
                label = format!("{label} · {currency}");
            }
            let mut series = ChartSeries {
                id: format!("{place}|{}", currency.unwrap_or(0)),
                label,
                ..ChartSeries::default()
            };
            for cell in cells.clone() {
                let (point, words) = match number(cell) {
                    Some((value, own)) if own == *currency => {
                        (value, text(tx, column.kind, cell, None)?)
                    }
                    _ => (Dec::ZERO, String::new()),
                };
                series.points.push(point);
                series.texts.push(words);
            }
            data.series.push(series);
        }
    }
    data.series.truncate(MAX_SERIES);
    Ok(Some(data))
}

fn number(cell: &ReportCell) -> Option<(Dec, Option<i64>)> {
    match cell {
        ReportCell::Number(value) => Some((*value, None)),
        ReportCell::Money(value, currency) => Some((*value, Some(*currency))),
        _ => None,
    }
}

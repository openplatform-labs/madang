//! The table of an x2many on a form, to read and to edit.

use super::cells::{self, Names};
use super::change::{Where, Wrong};
use super::condition::Values;
use super::kept::{Kept, KeptTable};
use super::look::{Look, closed_cells, is_fixed};
use super::sheet::{Column, Table};
use crate::a2ui::{Line, LineCell, LineCellKind, LineColumn, LineKind, Named, Ref, SelectOption};
use crate::format::digits_of;
use crate::source::Source;
use crate::spot::{Spot, options};
use crate::views::Views;
use mbase::{Dec, Res};
use mkernel::{DraftLine, Kind, Query, Tx, Value, field};

/// `lines` tell the currency of the amounts; without any it is `currency`, that of the document.
pub fn columns(
    tx: &mut Tx,
    views: &Views,
    model: &str,
    table: &Table,
    lines: &[DraftLine],
    currency: Option<i64>,
) -> Res<Vec<LineColumn>> {
    let mut found = Vec::new();
    for column in &table.columns {
        let field = column.at.field;
        let kind = cells::kind(field);
        let has_source = matches!(kind, LineCellKind::Record | LineCellKind::Records);
        let source = Source::Field {
            model: model.to_string(),
            field: table.view.field.clone(),
            column: Some(column.view.path.clone()),
        };
        found.push(LineColumn {
            field: column.view.path.clone(),
            label: column.label().to_string(),
            kind,
            width: column.view.width,
            readonly: !column.is_input,
            required: column.is_input && field.required,
            source: if has_source && column.is_input {
                source.text()
            } else {
                String::new()
            },
            digits: match &field.kind {
                Kind::Id | Kind::Int => Some(0),
                Kind::Dec { digits } => Some(*digits),
                Kind::Money { .. } => {
                    let path = tx
                        .registry()
                        .currency_path(table.model, &column.view.path)?;
                    let of_line = |line: &DraftLine| {
                        let currency = line.values.get(path.as_ref()?)?;
                        currency.as_ref_id()
                    };
                    let own = lines.iter().find_map(of_line);
                    Some(money_digits(tx, column.at, own.or(currency))?)
                }
                _ => None,
            },
            options: marked_options(views, column.at),
            ..LineColumn::default()
        });
    }
    Ok(found)
}

/// Leaves out the closed columns and those that say nothing in any line: all of them on a page to read, and beside inputs
/// those that hide a zero. An empty table to read keeps its head.
pub fn telling(
    table: &Table,
    look: &Look,
    mut columns: Vec<LineColumn>,
    lines: &[Line],
    is_read: bool,
) -> Vec<LineColumn> {
    let field = &table.view.field;
    let is_open = |column: &LineColumn| {
        let mut closed = look.closed_columns.iter();
        !closed.any(|(table, path)| table == field && *path == column.field)
    };
    columns.retain(is_open);
    for column in &mut columns {
        let place = (field.clone(), column.field.clone());
        column.opens = look.opens.get(&place).cloned().unwrap_or_default();
        column.screen_only = look.internal_columns.contains(&place);
    }
    let items: Vec<&Line> = lines
        .iter()
        .filter(|line| line.kind == LineKind::Item)
        .collect();
    let says_something = |name: &String| {
        let mut cells = items.iter().flat_map(|line| line.cells.0.iter());
        cells.any(|(known, cell)| known == name && !is_blank(cell))
    };
    if is_read && items.is_empty() {
        return columns;
    }
    columns.retain(|column| {
        let known = table.column(&column.field);
        let is_quiet = known.is_some_and(|known| known.view.hides_zero && !known.is_input);
        !(is_read || is_quiet) || says_something(&column.field)
    });
    columns
}

/// Makes the words of a line that has a page of its own the way to it.
pub fn lead(columns: &mut [LineColumn], lines: &mut [Line]) {
    for column in columns {
        if column.kind != LineCellKind::Text || column.opens.is_empty() {
            continue;
        }
        column.kind = LineCellKind::Record;
        for line in lines.iter_mut() {
            for (name, cell) in &mut line.cells.0 {
                if let LineCell::Text(text) = cell
                    && *name == column.field
                {
                    let id = if text.is_empty() {
                        String::new()
                    } else {
                        line.id.clone()
                    };
                    let label = std::mem::take(text);
                    *cell = LineCell::Record(Ref { id, label });
                }
            }
        }
    }
}

fn is_blank(cell: &LineCell) -> bool {
    match cell {
        LineCell::Text(text) => text.is_empty(),
        LineCell::Number(number) => number.is_none(),
        LineCell::Record(record) => record.id.is_empty(),
        LineCell::Records(records) => records.is_empty(),
        LineCell::Check(_) => false,
    }
}

/// How many digits an amount has after the point.
pub fn money_digits(tx: &mut Tx, at: Spot<'_>, currency: Option<i64>) -> Res<usize> {
    let model = tx.registry().currency_model(at.model, &at.field.name)?;
    match currency {
        Some(currency) if tx.exists(model, currency)? => {
            let rounding = tx.sudo(|tx| tx.dec(model, currency, "rounding"))?;
            Ok(digits_of(rounding))
        }
        _ => Ok(2),
    }
}

pub fn select_options(at: Spot<'_>) -> Vec<SelectOption> {
    options(at.field)
        .iter()
        .map(|(value, label)| SelectOption {
            value: value.clone(),
            label: label.clone(),
            ..SelectOption::default()
        })
        .collect()
}

/// With the tones of states.
fn marked_options(views: &Views, at: Spot<'_>) -> Vec<SelectOption> {
    let mut found = select_options(at);
    if views.is_state(at) {
        for option in &mut found {
            option.tone = Some(views.tone(at.model, &at.field.name, &option.value));
        }
    }
    found
}

/// The lines of a draft, as the next request is compared with them.
pub fn edited(
    tx: &mut Tx,
    names: &mut Names,
    table: &Table,
    kept: &KeptTable,
    lines: &[DraftLine],
) -> Res<Vec<Line>> {
    let mut found = Vec::new();
    for line in lines {
        let mut row = row(tx, names, table, line, false)?;
        row.id = kept.row(line.id);
        row.readonly = closed_cells(tx, table, &line.values, line.id < 0)?;
        row.fixed = is_fixed(tx, table, &line.values)?;
        found.push(row);
    }
    frame(table, &mut found)?;
    Ok(found)
}

/// The saved lines of a record that the user may read.
pub fn saved(
    tx: &mut Tx,
    names: &mut Names,
    model: &str,
    id: i64,
    table: &Table,
) -> Res<(Vec<Line>, Vec<DraftLine>)> {
    let mut all = tx.links(model, id, &table.view.field)?;
    if !table.view.sort.is_empty() {
        let these = Query::new(field("id").is_in(all)).archived();
        let these = these.order(&table.view.sort);
        all = tx.sudo(|tx| tx.page(table.model, &these))?;
    }
    let mut ids = Vec::new();
    for line in all {
        if tx.may_record(table.model, line, mkernel::Access::Read)? {
            ids.push(line);
        }
    }
    let mut paths = Vec::new();
    for path in table.paths(tx.registry())? {
        if tx.may_see(table.model, &path)? {
            paths.push(path);
        }
    }
    let want: Vec<&str> = paths.iter().map(|path| path.as_str()).collect();
    let mut lines = Vec::new();
    for (id, row) in ids.iter().zip(tx.read(table.model, &ids, &want)?) {
        lines.push(DraftLine {
            id: *id,
            values: paths.iter().cloned().zip(row).collect(),
        });
    }
    let mut found = Vec::new();
    for line in &lines {
        found.push(row(tx, names, table, line, true)?);
    }
    frame(table, &mut found)?;
    Ok((found, lines))
}

/// Headings and notes are only words. A heading also has the sum of the items below it, if the last column is an amount.
fn frame(table: &Table, lines: &mut [Line]) -> Res<()> {
    let last = table.columns.last();
    let last = last.filter(|column| cells::kind(column.at.field) == LineCellKind::Money);
    let mut sum = Dec::ZERO;
    for line in lines.iter_mut().rev() {
        if line.kind == LineKind::Item {
            let is_last = |name: &str| last.is_some_and(|column| column.view.path == name);
            for (name, cell) in &line.cells.0 {
                if let LineCell::Number(Some(amount)) = cell
                    && is_last(name)
                {
                    sum = sum.add(*amount)?;
                }
            }
            continue;
        }
        let title = table.title_field();
        line.cells.0.retain(|(name, _)| name == title);
        if line.kind == LineKind::Section {
            if let Some(column) = last {
                let total = LineCell::Number(Some(sum));
                line.cells.0.push((column.view.path.clone(), total));
            }
            sum = Dec::ZERO;
        }
    }
    Ok(())
}

fn row(
    tx: &mut Tx,
    names: &mut Names,
    table: &Table,
    line: &DraftLine,
    is_read: bool,
) -> Res<Line> {
    let mut cells = Vec::new();
    for column in &table.columns {
        let path = &column.view.path;
        let value = line.values.get(path).unwrap_or(&Value::Null);
        let mut cell = cells::write(tx, names, column.at.field, value)?;
        if is_read || !column.is_input {
            if column.view.hides_zero && cell == LineCell::Number(Some(Dec::ZERO)) {
                cell = LineCell::Number(None);
            }
            if let (LineCell::Number(Some(number)), Some(digits)) = (&cell, column.at.field.shown) {
                cell = LineCell::Number(Some(number.round_digits(digits)?));
            }
        }
        cells.push((path.clone(), cell));
    }
    Ok(Line {
        id: line.id.to_string(),
        cells: Named(cells),
        kind: kind_of(table, &line.values),
        ..Line::default()
    })
}

/// Whether the line is an item, a heading or a note.
pub fn kind_of(table: &Table, values: &Values) -> LineKind {
    let kind = table
        .sections()
        .and_then(|sections| values.get(&sections.kind));
    match kind {
        Some(Value::Text(kind)) if kind == "section" => LineKind::Section,
        Some(Value::Text(kind)) if kind == "note" => LineKind::Note,
        _ => LineKind::Item,
    }
}

/// Puts the errors on the lines that they are about, with what the user has typed there.
pub fn mark(lines: &mut [Line], field: &str, wrong: &[Wrong]) {
    for error in wrong {
        let Where::Cell { table, row, cell } = &error.at else {
            continue;
        };
        let found = lines
            .iter_mut()
            .find(|line| table == field && line.id == *row);
        let Some(line) = found else {
            continue;
        };
        line.errors.0.push((cell.clone(), error.text.clone()));
        if let Some(typed) = &error.typed {
            put(&mut line.cells, cell, cells::as_typed(typed));
        }
    }
}

fn put(cells: &mut Named<LineCell>, name: &str, value: LineCell) {
    match cells.0.iter_mut().find(|(known, _)| known == name) {
        Some((_, cell)) => *cell = value,
        None => cells.0.push((name.to_string(), value)),
    }
}

/// The new lines that nobody has put anything into and that couldn't be saved as they are, or don't say what they are
/// about: the first input is empty, and all others are only as they were given.
pub fn untouched(kept: &Kept, table: &Table, lines: &[DraftLine]) -> Vec<i64> {
    let state = kept.known_table(&table.view.field);
    let is_blank = |line: &&DraftLine| {
        let row = state.map(|state| state.row(line.id));
        let is_untouched = state.is_some_and(|state| {
            let mut made = state.made.iter();
            made.any(|made| Some(&made.id) == row.as_ref() && !made.is_touched)
        });
        let is_empty = |column: &&Column| {
            line.values
                .get(&column.view.path)
                .is_none_or(|value| value.is_empty())
        };
        let mut inputs = table.columns.iter().filter(|column| column.is_input);
        let lacks = inputs.any(|column| column.at.field.required && is_empty(&column));
        let first = table.columns.iter().find(|column| column.is_input);
        line.id < 0 && is_untouched && (lacks || first.is_none_or(|column| is_empty(&column)))
    };
    let blank = lines.iter().filter(is_blank);
    blank.map(|line| line.id).collect()
}

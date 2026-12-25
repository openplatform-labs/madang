//! What the conditions of a form come to for the values that it has now.

use super::condition::{Values, holds};
use super::draft::Filled;
use super::sheet::{Block, Column, Sheet, Table};
use crate::shell::is_only_company;
use mbase::Res;
use mkernel::{Domain, Tx, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Default)]
pub struct Look {
    /// The ids of sections.
    pub closed_sections: BTreeSet<String>,
    /// The fields of tables, and the ids of sums.
    pub closed_tables: BTreeSet<String>,
    /// Fields of tables, each with a path in its lines.
    pub closed_columns: BTreeSet<(String, String)>,
    /// On a page to read: the sections and columns that stay off the paper.
    pub internal_sections: BTreeSet<String>,
    pub internal_columns: BTreeSet<(String, String)>,
    /// By the paths of items, as the others below.
    pub hidden: BTreeSet<String>,
    pub readonly: BTreeSet<String>,
    pub required: BTreeSet<String>,
    /// On a page to read: the forms that names in tables lead to, by the field of the table and the column.
    pub opens: BTreeMap<(String, String), String>,
}

pub fn of_form(tx: &mut Tx, form: &Filled) -> Res<Look> {
    let (sheet, values) = (&form.sheet, &form.values);
    let model = sheet.view.model.as_str();
    let is_saved = form.kept.id.is_some();
    let mut look = Look::default();
    for block in &sheet.blocks {
        if let Some((name, when)) = table_condition(block)
            && !holds(tx, model, when, values)?
        {
            look.closed_tables.insert(name.to_string());
        }
        if let Block::Table(table) = block {
            if !is_saved && !table.is_input {
                look.closed_tables.insert(table.view.field.clone());
            }
            for column in &table.columns {
                if !holds(tx, model, &column.view.when, values)? {
                    look.closed_columns.insert(place_of(table, column));
                }
            }
        }
        let Block::Section(section, entries) = block else {
            continue;
        };
        let is_open = holds(tx, model, &section.when, values)?;
        let mut is_empty = true;
        for entry in entries {
            let path = &entry.item.path;
            if !is_open
                || is_only_company(tx, entry.at.field)?
                || !entry.is_input && says_nothing(values.get(path), is_saved)
                || !holds(tx, model, &entry.item.when, values)?
            {
                look.hidden.insert(path.clone());
                continue;
            }
            is_empty = false;
            let is_closed = entry.item.is_once && is_saved;
            if is_closed || holds(tx, model, &entry.item.readonly_when, values)? {
                look.readonly.insert(path.clone());
            }
            let is_required = entry.is_input
                && (entry.at.field.required
                    || holds(tx, model, &entry.item.required_when, values)?);
            if is_required {
                look.required.insert(path.clone());
            }
        }
        if !is_open || is_empty {
            look.closed_sections.insert(section.id.clone());
        }
    }
    Ok(look)
}

/// What nobody can fill in here shows as soon as there is something in it. Before the first saving, 0 is nothing yet.
fn says_nothing(value: Option<&Value>, is_saved: bool) -> bool {
    match value {
        Some(Value::Dec(number)) => !is_saved && number.is_zero(),
        Some(Value::Int(number)) => !is_saved && *number == 0,
        Some(value) => value.is_empty(),
        None => true,
    }
}

fn table_condition<'b>(block: &'b Block<'_>) -> Option<(&'b str, &'b Domain)> {
    match block {
        Block::Section(..) => None,
        Block::Table(table) => Some((table.view.field.as_str(), &table.view.when)),
        Block::Totals(totals, _) => Some((totals.id.as_str(), &totals.when)),
    }
}

fn place_of(table: &Table, column: &Column) -> (String, String) {
    (table.view.field.clone(), column.view.path.clone())
}

/// The columns of a line that can't be edited in it.
pub fn closed_cells(tx: &mut Tx, table: &Table, values: &Values, is_new: bool) -> Res<Vec<String>> {
    let mut closed = Vec::new();
    for column in table.columns.iter().filter(|column| column.is_input) {
        let is_closed = !is_new && !table.can_change;
        if is_closed || holds(tx, table.model, &column.view.readonly_when, values)? {
            closed.push(column.view.path.clone());
        }
    }
    Ok(closed)
}

/// Whether the line has to stay.
pub fn is_fixed(tx: &mut Tx, table: &Table, values: &Values) -> Res<bool> {
    if table.view.fixed_when == Domain::Nothing {
        return Ok(false);
    }
    holds(tx, table.model, &table.view.fixed_when, values)
}

/// The same for a saved record.
pub fn of_record(tx: &mut Tx, sheet: &Sheet, id: i64) -> Res<Look> {
    let model = sheet.view.model.as_str();
    let mut look = Look::default();
    for block in &sheet.blocks {
        if let Some((name, when)) = table_condition(block)
            && !tx.sudo(|tx| tx.matches(model, id, when))?
        {
            look.closed_tables.insert(name.to_string());
        }
        if let Block::Table(table) = block {
            for column in &table.columns {
                if !tx.sudo(|tx| tx.matches(model, id, &column.view.when))? {
                    look.closed_columns.insert(place_of(table, column));
                }
                if is_internal(tx, model, id, &column.view.internal_when)? {
                    look.internal_columns.insert(place_of(table, column));
                }
            }
        }
        let Block::Section(section, entries) = block else {
            continue;
        };
        let is_open = tx.sudo(|tx| tx.matches(model, id, &section.when))?;
        if is_internal(tx, model, id, &section.internal_when)? {
            look.internal_sections.insert(section.id.clone());
        }
        for entry in entries {
            if !is_open
                || is_only_company(tx, entry.at.field)?
                || !tx.sudo(|tx| tx.matches(model, id, &entry.item.when))?
            {
                look.hidden.insert(entry.item.path.clone());
            }
        }
    }
    Ok(look)
}

/// Whether one of the conditions that keep a part off the paper holds for this record.
pub fn is_internal(tx: &mut Tx, model: &str, id: i64, conditions: &[Domain]) -> Res<bool> {
    for condition in conditions {
        if tx.sudo(|tx| tx.matches(model, id, condition))? {
            return Ok(true);
        }
    }
    Ok(false)
}

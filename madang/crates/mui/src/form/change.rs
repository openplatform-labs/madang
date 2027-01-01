//! What the user has done on a form since the last answer: the difference between what the browser sends and what it was
//! given.

use super::cells;
use super::kept::{Kept, KeptTable, Made};
use super::order;
use super::sheet::{Entry, Sheet, Table};
use super::wire::malformed;
use crate::a2ui::{InputKind, LineKind};
use crate::extras::is_key;
use mbase::{Error, Json, Res};
use mkernel::{Cmd, Kind, Tx, Vals, Value};
use std::collections::{BTreeMap, BTreeSet};

/// With many more, the browser couldn't send the form back, and every keystroke would keep the others waiting.
const MAX_LINES: usize = 1_000;

/// A place on a form that the user can change.
#[derive(Debug, Clone, PartialEq)]
pub enum Where {
    Field(String),
    Cell {
        table: String,
        row: String,
        cell: String,
    },
    /// A table as a whole.
    Table(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub at: Where,
    pub what: Did,
    /// What the input holds.
    pub typed: Json,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Did {
    Set(Value),
    /// A new line, with the kind if it is a heading or a note.
    Add(Option<(String, LineKind)>),
    /// The line is only taken off, not deleted, if it `is_link`.
    Remove {
        row: String,
        is_link: bool,
    },
    Order {
        row: String,
        field: String,
        number: i64,
    },
}

/// Something that is wrong at one place of the form.
#[derive(Debug, Clone, PartialEq)]
pub struct Wrong {
    pub at: Where,
    pub text: String,
    /// What the input holds, if it isn't the value of the draft.
    pub typed: Option<Json>,
}

#[derive(Debug, Clone, Default)]
pub struct Changes {
    pub steps: Vec<Step>,
    pub wrong: Vec<Wrong>,
    /// The labels of what the user can't change, but the browser has.
    pub refused: Vec<String>,
    /// The lines of the tables as the user has them.
    pub rows: BTreeMap<String, Vec<String>>,
}

/// `sent` is what the browser has at `/draft`. New lines are counted into `kept`.
pub fn read(tx: &mut Tx, sheet: &Sheet, kept: &mut Kept, sent: &Json) -> Res<Changes> {
    let mut changes = Changes::default();
    for (name, value) in sent.as_obj().ok_or_else(malformed)? {
        if let Some(entry) = sheet.entry(name) {
            field(tx, entry, kept, value, &mut changes)?;
        } else if let Some(table) = sheet.table(name) {
            lines(tx, table, kept, value, &mut changes)?;
        } else if kept.shown.get(name).is_none() && !is_key(name) {
            return Err(foreign(name));
        }
    }
    Ok(changes)
}

/// The steps as changes to the draft.
pub fn vals(steps: &[&Step], kept: &Kept) -> Res<Vals> {
    let mut vals = Vals::new();
    let mut tables: BTreeMap<&str, Vec<Cmd>> = BTreeMap::new();
    for step in steps {
        let (field, row, cell) = match &step.at {
            Where::Field(path) => {
                if let Did::Set(value) = &step.what {
                    vals.put(path, value.clone());
                }
                continue;
            }
            Where::Cell { table, row, cell } => (table, row.as_str(), cell.as_str()),
            Where::Table(table) => (table, "", ""),
        };
        let table = kept.known_table(field).ok_or_else(malformed)?;
        let commands = tables.entry(field.as_str()).or_default();
        let number = |row: &str| table.number(row).ok_or_else(malformed);
        match &step.what {
            Did::Set(value) => write(commands, number(row)?, cell, value.clone()),
            Did::Add(kind) => commands.push(Cmd::Create(match kind {
                Some((field, kind)) => Vals::new().set(field, kind.as_str()),
                None => Vals::new(),
            })),
            Did::Remove { row, is_link } => {
                let row = number(row)?;
                commands.push(if *is_link && row > 0 {
                    Cmd::Unlink(row)
                } else {
                    Cmd::Delete(row)
                });
            }
            Did::Order {
                row,
                field,
                number: place,
            } => write(commands, number(row)?, field, Value::Int(*place)),
        }
    }
    for (field, commands) in tables {
        vals.put(field, commands);
    }
    Ok(vals)
}

/// The changes to one line go into one command.
fn write(commands: &mut Vec<Cmd>, line: i64, field: &str, value: Value) {
    if let Some(Cmd::Update(last, vals)) = commands.last_mut()
        && *last == line
    {
        vals.put(field, value);
        return;
    }
    commands.push(Cmd::Update(line, Vals::new().set(field, value)));
}

fn field(tx: &mut Tx, entry: &Entry, kept: &Kept, sent: &Json, changes: &mut Changes) -> Res<()> {
    let path = &entry.item.path;
    let before = kept.shown.get(path).unwrap_or(&Json::Null);
    if cells::is_same(sent, before) {
        return Ok(());
    }
    if kept.is_closed(path) {
        changes.refuse(entry.label());
        return Ok(());
    }
    let value = if entry.item.input == Some(InputKind::File) {
        cells::read_file(sent)
    } else {
        cells::read(tx, entry.at.field, &entry.item.suffix, sent)
    };
    changes.set(Where::Field(path.clone()), value, sent)
}

fn lines(
    tx: &mut Tx,
    table: &Table,
    kept: &mut Kept,
    sent: &Json,
    changes: &mut Changes,
) -> Res<()> {
    let name = table.view.field.as_str();
    let shown: Vec<Json> = kept
        .shown
        .get(name)
        .and_then(|rows| rows.as_arr())
        .unwrap_or(&[])
        .to_vec();
    if kept.is_closed(name) {
        if *sent != Json::Arr(shown) {
            changes.refuse(table.label());
        }
        return Ok(());
    }
    let mut known: BTreeMap<&str, &Json> = BTreeMap::new();
    for row in &shown {
        known.insert(row.str("id")?, row);
    }
    let kept = kept.table(name)?;
    let mut rows = Vec::new();
    let mut seen = BTreeSet::new();
    let sent = sent.as_arr().ok_or_else(malformed)?;
    for row in sent {
        let id = row.str("id")?;
        if !seen.insert(id) {
            return Err(malformed());
        }
        let before = known.get(id).copied();
        if before.is_none() && sent.len() > MAX_LINES {
            return Err(Error::Invalid(format!(
                "'{}'은(는) 1,000줄까지 적을 수 있습니다. 문서를 나누어 주십시오.",
                table.label()
            )));
        }
        if before.is_none() && !add_row(table, kept, row, id, changes)? {
            continue;
        }
        rows.push(id.to_string());
        row_cells(tx, table, kept, row, before, changes)?;
    }
    let mut has_put_back = false;
    for row in &shown {
        let id = row.str("id")?;
        if seen.contains(id) {
            continue;
        }
        if !table.can_remove || row.bool("fixed").unwrap_or(false) {
            changes.refuse(table.label());
            seen.insert(id);
            has_put_back = true;
            continue;
        }
        changes.steps.push(Step {
            at: Where::Table(name.to_string()),
            what: Did::Remove {
                row: id.to_string(),
                is_link: matches!(table.field.kind, Kind::Links { .. }),
            },
            typed: Json::Null,
        });
    }
    if has_put_back {
        rows = in_their_places(&shown, &seen, &rows, &known);
    }
    if table.can_move {
        for (row, number) in order::numbers(&kept.order, &rows) {
            changes.steps.push(Step {
                at: Where::Table(name.to_string()),
                what: Did::Order {
                    row,
                    field: table.view.sequence.clone(),
                    number,
                },
                typed: Json::Null,
            });
        }
    }
    changes.rows.insert(name.to_string(), rows);
    Ok(())
}

/// The lines in the order in which they were shown, with those that are put back, and the new ones after them.
fn in_their_places(
    shown: &[Json],
    kept: &BTreeSet<&str>,
    rows: &[String],
    known: &BTreeMap<&str, &Json>,
) -> Vec<String> {
    let old = shown.iter().filter_map(|row| row.str("id").ok());
    let new = rows.iter().map(|id| id.as_str());
    old.filter(|id| kept.contains(id))
        .chain(new.filter(|id| !known.contains_key(id)))
        .map(|id| id.to_string())
        .collect()
}

/// Whether the line may be added. Its cells come next.
fn add_row(
    table: &Table,
    kept: &mut KeptTable,
    row: &Json,
    id: &str,
    changes: &mut Changes,
) -> Res<bool> {
    // The id of a line that belongs to another document, or one that was never here.
    if !id.starts_with("new_") || id.len() > 64 {
        return Err(foreign(table.label()));
    }
    if !table.can_add {
        changes.refuse(table.label());
        return Ok(false);
    }
    // It was taken off before, and the browser has brought it back.
    if kept.made.iter().any(|made| made.id == id) {
        return Ok(false);
    }
    let kind = LineKind::parse(row.str("kind").unwrap_or("item")).ok_or_else(malformed)?;
    let kind = match (kind, table.sections()) {
        (LineKind::Item, _) => None,
        (kind, Some(sections)) => Some((sections.kind.clone(), kind)),
        (_, None) => return Err(malformed()),
    };
    kept.made.push(Made {
        id: id.to_string(),
        is_touched: kind.is_some(),
    });
    changes.steps.push(Step {
        at: Where::Table(table.view.field.clone()),
        what: Did::Add(kind),
        typed: Json::Null,
    });
    Ok(true)
}

/// The cells of a line that differ from `before`, or from those of a new line.
fn row_cells(
    tx: &mut Tx,
    table: &Table,
    kept: &mut KeptTable,
    row: &Json,
    before: Option<&Json>,
    changes: &mut Changes,
) -> Res<()> {
    let id = row.str("id")?;
    let is_new = kept.made.iter().any(|made| made.id == id);
    let blank = kept.blank.clone();
    let old = match before {
        Some(before) => before.get("cells"),
        None => Some(&blank),
    };
    let old = old.ok_or_else(malformed)?;
    let locked = before.and_then(|it| it.get("readonly")).cloned();
    let is_locked = |cell: &str| {
        let cells = locked.as_ref().and_then(|cells| cells.as_arr());
        let is_it = |name: &Json| name.as_str() == Some(cell);
        cells.unwrap_or(&[]).iter().any(is_it)
    };
    let cells = row.get("cells").and_then(|cells| cells.as_obj());
    for (cell, value) in cells.ok_or_else(malformed)? {
        let old = old.get(cell);
        if old.is_some_and(|old| cells::is_same(old, value)) {
            continue;
        }
        let Some(column) = table.column(cell) else {
            if old.is_none() {
                return Err(foreign(cell));
            }
            continue;
        };
        if !column.is_input || is_locked(cell) || (!is_new && !table.can_change) {
            changes.refuse(column.label());
            continue;
        }
        kept.touch(id);
        let at = Where::Cell {
            table: table.view.field.clone(),
            row: id.to_string(),
            cell: cell.clone(),
        };
        changes.set(at, cells::read(tx, column.at.field, "", value), value)?;
    }
    Ok(())
}

impl Changes {
    fn set(&mut self, at: Where, value: Res<Value>, typed: &Json) -> Res<()> {
        match value {
            Ok(value) => self.steps.push(Step {
                at,
                what: Did::Set(value),
                typed: typed.clone(),
            }),
            Err(Error::Invalid(text)) => self.wrong.push(Wrong {
                at,
                text,
                typed: Some(typed.clone()),
            }),
            Err(Error::Overflow) => self.wrong.push(Wrong {
                at,
                text: "너무 큰 수입니다.".to_string(),
                typed: Some(typed.clone()),
            }),
            Err(error) => return Err(error),
        }
        Ok(())
    }

    pub fn refuse(&mut self, label: &str) {
        if !self.refused.iter().any(|known| known == label) {
            self.refused.push(label.to_string());
        }
    }
}

/// No input of ours has this name, so the request is made up.
fn foreign(name: &str) -> Error {
    Error::Access(format!("이 화면에서 고칠 수 없는 항목입니다: {name}"))
}

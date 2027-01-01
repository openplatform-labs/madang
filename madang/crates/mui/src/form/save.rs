//! Writes a form.

use super::change::{Where, Wrong};
use super::draft::{Filled, filled, is_users};
use super::kept::Kept;
use super::saved::{self, SavedForm};
use super::sheet::{Column, Table};
use super::{lines, look, update};
use crate::a2ui::LineKind;
use crate::ask::Ask;
use crate::blame::{self, Blame};
use crate::place::FormPlace;
use crate::reply::Reply;
use crate::views::FormView;
use mbase::crypto::{sha256, to_hex};
use mbase::{Error, Json, Res};
use mkernel::{Cmd, DraftLine, Tx, Vals};

pub const LOOK_AT_ERRORS: &str = "저장하지 못했습니다. 표시한 곳을 고쳐 주십시오.";

/// A form that has been written.
#[derive(Debug, Clone, PartialEq)]
pub struct Stored {
    pub id: i64,
    /// It was written before, and the answer got lost.
    pub is_repeated: bool,
}

/// Saves the form of this request. `None` if something in it is wrong; then the reply has the errors and the form stays
/// as it is. It fails with `Error::Conflict` if somebody else has saved the record since the form was opened.
pub fn store(
    ask: &Ask,
    tx: &mut Tx,
    reply: &mut Reply,
    view: &FormView,
    place: &FormPlace,
) -> Res<Option<Stored>> {
    let kept = Kept::of_place(tx, ask.main, place)?;
    let digest = digest(ask.main);
    let name = kept.name.clone();
    if let Some(saved) = saved::find(tx, &name)? {
        if saved.digest != digest {
            return Err(Error::Conflict(
                "이 문서는 이미 저장되었습니다. 저장한 문서를 열어 고쳐 주십시오.".to_string(),
            ));
        }
        return Ok(Some(Stored {
            id: saved.id,
            is_repeated: true,
        }));
    }
    let mut form = filled(ask, tx, view, kept, &[])?;
    let missing = missing(tx, &form, |_| false)?;
    form.wrong.extend(missing);
    if !form.is_fine() {
        let notice = refusal(&form.refused).unwrap_or_else(|| LOOK_AT_ERRORS.to_string());
        update::send(ask, tx, reply, place, &mut form, &notice)?;
        return Ok(None);
    }
    let vals = without_untouched(&form);
    let seen = form.kept.seen;
    let written = tx.attempt(|tx| {
        let id = tx.save(&view.model, place.id, seen, vals)?;
        form.extras.save(tx, &view.model, id)?;
        Ok(id)
    });
    match written {
        Ok(id) => {
            saved::keep(tx, &name, SavedForm { id, digest })?;
            Ok(Some(Stored {
                id,
                is_repeated: false,
            }))
        }
        Err(error) if is_users(&error) => {
            let text = error.user_message();
            let wrong = blamed(tx, &form, &text)?;
            let notice = if wrong.is_empty() {
                text
            } else if matches!(blame::of(&text), Blame::Missing(names) if names.len() > wrong.len())
            {
                format!("{LOOK_AT_ERRORS} {text}")
            } else {
                // The text stands at its place, and the cursor goes there.
                LOOK_AT_ERRORS.to_string()
            };
            form.wrong.extend(wrong);
            update::send(ask, tx, reply, place, &mut form, &notice)?;
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

fn digest(main: &Json) -> String {
    let draft = main.get("draft").unwrap_or(&Json::Null);
    to_hex(&sha256(draft.to_string().as_bytes()))
}

/// The words for changes that were put back.
pub fn refusal(labels: &[String]) -> Option<String> {
    if labels.is_empty() {
        return None;
    }
    Some(format!(
        "고칠 수 없는 항목이라 되돌렸습니다: {}",
        labels.join(", ")
    ))
}

/// Inputs that are empty although `Item::required_when` asks for them, or `Field::required` where `counts` says so for
/// the label. The kernel decides about the latter, since some fields get their value only when they are saved.
fn missing<F: Fn(&str) -> bool>(tx: &mut Tx, form: &Filled, counts: F) -> Res<Vec<Wrong>> {
    let look = look::of_form(tx, form)?;
    let mut found = Vec::new();
    for entry in form.sheet.entries() {
        let path = &entry.item.path;
        let is_empty = form.values.get(path).is_none_or(|value| value.is_empty());
        let field = entry.at.field;
        let is_wanted = look.required.contains(path) && (!field.required || counts(&field.label));
        let at = Where::Field(path.clone());
        if entry.is_input && is_empty && is_wanted && !is_wrong(form, &at) {
            found.push(lacks(at, entry.label()));
        }
    }
    for table in form.sheet.tables() {
        let Some(state) = form.kept.known_table(&table.view.field) else {
            continue;
        };
        for line in form.lines.get(&table.view.field).into_iter().flatten() {
            if lines::kind_of(table, &line.values) != LineKind::Item {
                continue;
            }
            for column in table.columns.iter().filter(|column| column.is_input) {
                let value = line.values.get(&column.view.path);
                let at = Where::Cell {
                    table: table.view.field.clone(),
                    row: state.row(line.id),
                    cell: column.view.path.clone(),
                };
                if column.at.field.required
                    && counts(&column.at.field.label)
                    && value.is_none_or(|value| value.is_empty())
                    && !is_wrong(form, &at)
                {
                    found.push(lacks(at, column.label()));
                }
            }
        }
    }
    Ok(found)
}

fn lacks(at: Where, label: &str) -> Wrong {
    Wrong {
        at,
        text: blame::lacks(label),
        typed: None,
    }
}

fn is_wrong(form: &Filled, at: &Where) -> bool {
    form.wrong.iter().any(|wrong| wrong.at == *at)
}

/// The places that an error of the kernel is about.
fn blamed(tx: &mut Tx, form: &Filled, text: &str) -> Res<Vec<Wrong>> {
    let label = match blame::of(text) {
        Blame::Missing(names) => return missing(tx, form, |label| names.contains(&label)),
        Blame::Wrong(label) => label,
        Blame::Nobody => return Ok(Vec::new()),
    };
    let mut places = Vec::new();
    for entry in form.sheet.entries() {
        if entry.is_input && entry.at.field.label == label {
            places.push(Where::Field(entry.item.path.clone()));
        }
    }
    for table in form.sheet.tables() {
        let mut columns = table.columns.iter();
        let column = columns.find(|column| column.at.field.label == label);
        let Some(column) = column.filter(|_| table.is_input) else {
            continue;
        };
        let lacking = if blame::asks_for_value(text) {
            empty_cells(form, table, column)
        } else {
            Vec::new()
        };
        let lacking = blame::only_one(lacking).pop();
        places.push(lacking.unwrap_or(Where::Table(table.view.field.clone())));
    }
    let wrong = |at: Where| Wrong {
        at,
        text: text.to_string(),
        typed: None,
    };
    Ok(blame::only_one(places).into_iter().map(wrong).collect())
}

/// The inputs of a column with nothing in them.
fn empty_cells(form: &Filled, table: &Table, column: &Column) -> Vec<Where> {
    let Some(state) = form.kept.known_table(&table.view.field) else {
        return Vec::new();
    };
    let drafts = form.lines.get(&table.view.field);
    let drafts = drafts.map_or(&[][..], |lines| lines.as_slice());
    let left_out = lines::untouched(&form.kept, table, drafts);
    let items = drafts.iter().filter(|line| {
        lines::kind_of(table, &line.values) == LineKind::Item && !left_out.contains(&line.id)
    });
    let is_empty = |line: &&DraftLine| {
        let value = line.values.get(&column.view.path);
        column.is_input && value.is_none_or(|value| value.is_empty())
    };
    let cell = |line: &DraftLine| Where::Cell {
        table: table.view.field.clone(),
        row: state.row(line.id),
        cell: column.view.path.clone(),
    };
    items.filter(is_empty).map(cell).collect()
}

/// Errors that the browser shows for empty inputs stay until something is in them.
pub fn still_missing(tx: &mut Tx, form: &Filled, main: &Json) -> Res<Vec<Wrong>> {
    let all = missing(tx, form, |_| true)?;
    let had = |wrong: &Wrong| match &wrong.at {
        Where::Field(name) | Where::Table(name) => {
            let errors = main.get("errors");
            errors.and_then(|errors| errors.get(name)).is_some()
        }
        Where::Cell { table, row, cell } => {
            let rows = main.get("draft").and_then(|draft| draft.get(table));
            let mut rows = rows.and_then(|rows| rows.as_arr()).unwrap_or(&[]).iter();
            let row = rows.find(|it| it.str("id").is_ok_and(|id| id == row));
            let errors = row.and_then(|row| row.get("errors"));
            errors.and_then(|errors| errors.get(cell)).is_some()
        }
    };
    Ok(all.into_iter().filter(had).collect())
}

/// Without the new lines that were left as they came.
fn without_untouched(form: &Filled) -> Vals {
    let mut vals = form.kept.edits.clone();
    for table in form.sheet.tables() {
        let field = table.view.field.as_str();
        let drafts = form.lines.get(field).map(|lines| lines.as_slice());
        let dropped = lines::untouched(&form.kept, table, drafts.unwrap_or(&[]));
        if dropped.is_empty() {
            continue;
        }
        if let Some(mkernel::Input::Lines(mut commands)) = vals.take(field) {
            commands.extend(dropped.into_iter().map(Cmd::Delete));
            vals.put(field, commands);
        }
    }
    vals
}

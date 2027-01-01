//! What a company has added to its documents, on their screens: in a section of the form, and in the columns, the
//! conditions and the groups of a list. They are no fields, so nothing that takes the path of one can take them; the
//! names that the browser has for them are made here.

use crate::a2ui::{Cell, CellKind, FieldKind, InputKind, LineCell, SelectOption, Wire};
use crate::list::key::EMPTY;
use crate::typed;
use mbase::{Error, Json, Res, text};
use mkernel::{Extra, ExtraKind, ExtraTest, Tx, Value};
use std::collections::BTreeMap;

/// No path of a field has a number behind a point.
const PREFIX: &str = "extra.";
pub const SECTION: &str = "더한 항목";

pub fn key(extra: &Extra) -> String {
    format!("{PREFIX}{}", extra.id)
}

pub fn is_key(text: &str) -> bool {
    text.strip_prefix(PREFIX)
        .is_some_and(|rest| rest.starts_with(|first: char| first.is_ascii_digit()))
}

/// Those that lists use.
pub fn in_lists(tx: &mut Tx, model: &str) -> Res<Vec<Extra>> {
    let mut found = tx.extras(model)?;
    found.retain(|extra| extra.in_list);
    apart(tx, &mut found)?;
    Ok(found)
}

/// Those that a list can be put in groups by.
pub fn choices(tx: &mut Tx, model: &str) -> Res<Vec<Extra>> {
    let mut found = in_lists(tx, model)?;
    found.retain(|extra| matches!(extra.kind, ExtraKind::Choice(_)));
    Ok(found)
}

/// The one that the list is in groups by, if it isn't a field.
pub fn grouped(tx: &mut Tx, model: &str, group: &str) -> Res<Option<Extra>> {
    if !is_key(group) {
        return Ok(None);
    }
    let found = choices(tx, model)?;
    Ok(found.into_iter().find(|extra| key(extra) == group))
}

/// The documents by what they have there: those without it first, as on a board, and then the options in their order.
pub fn parts(extra: &Extra) -> Vec<(Value, String, ExtraTest)> {
    let mut parts = vec![(Value::Null, EMPTY.to_string(), ExtraTest::Empty)];
    for (id, name) in extra.options() {
        parts.push((Value::Ref(*id), name.clone(), ExtraTest::Is(*id)));
    }
    parts
}

/// Who works in two companies may have two of the same name.
fn apart(tx: &mut Tx, extras: &mut [Extra]) -> Res<()> {
    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    for extra in extras.iter() {
        let known = count.entry(extra.name.clone()).or_default();
        *known = known.saturating_add(1);
    }
    for extra in extras {
        if count.get(&extra.name).is_some_and(|count| *count > 1) {
            let company = extra.company;
            let company = tx.sudo(|tx| tx.label("res.company", company))?;
            extra.name = format!("{} ({company})", extra.name);
        }
    }
    Ok(())
}

/// As people read it.
pub fn shown(extra: &Extra, value: &Value) -> String {
    match value {
        Value::Text(text) => text.clone(),
        Value::Dec(number) => number.shown(),
        Value::Date(day) => day.to_string(),
        Value::Ref(option) => {
            let mut options = extra.options().iter();
            let found = options.find(|(id, _)| id == option);
            found.map(|(_, name)| name.clone()).unwrap_or_default()
        }
        _ => String::new(),
    }
}

pub fn cell_kind(extra: &Extra) -> CellKind {
    match extra.kind {
        ExtraKind::Number => CellKind::Number,
        ExtraKind::Date => CellKind::Date,
        ExtraKind::Text | ExtraKind::Choice(_) => CellKind::Text,
    }
}

pub fn field_kind(extra: &Extra) -> FieldKind {
    match extra.kind {
        ExtraKind::Number => FieldKind::Number,
        _ => FieldKind::Text,
    }
}

pub fn input_kind(extra: &Extra) -> InputKind {
    match extra.kind {
        ExtraKind::Text => InputKind::Text,
        ExtraKind::Number => InputKind::Number,
        ExtraKind::Date => InputKind::Date,
        ExtraKind::Choice(_) => InputKind::Select,
    }
}

pub fn options(extra: &Extra) -> Vec<SelectOption> {
    let all = extra.options().iter();
    all.map(|(id, name)| SelectOption {
        value: id.to_string(),
        label: name.clone(),
        tone: None,
    })
    .collect()
}

/// For these records, one row each.
pub fn cells(tx: &mut Tx, model: &str, extras: &[Extra], ids: &[i64]) -> Res<Vec<Vec<Cell>>> {
    let mut rows: Vec<Vec<Cell>> = ids.iter().map(|_| Vec::new()).collect();
    for extra in extras {
        let values = tx.extra_values(model, extra, ids)?;
        for (row, value) in rows.iter_mut().zip(values) {
            row.push(Cell::Text(shown(extra, &value)));
        }
    }
    Ok(rows)
}

/// As the input holds it.
pub fn write(value: &Value) -> Json {
    match value {
        Value::Dec(number) => LineCell::Number(Some(*number)),
        Value::Text(text) => LineCell::Text(text.clone()),
        Value::Date(day) => LineCell::Text(day.to_string()),
        Value::Ref(option) => LineCell::Text(option.to_string()),
        _ => LineCell::Text(String::new()),
    }
    .json()
}

/// What the input holds, as a value.
pub fn read(tx: &Tx, extra: &Extra, sent: &Json) -> Res<Value> {
    let whole = sent
        .as_str()
        .ok_or_else(|| Error::Invalid("입력을 읽을 수 없습니다.".to_string()))?;
    let words = text::trim(whole);
    if words.is_empty() {
        return Ok(Value::Null);
    }
    Ok(match &extra.kind {
        ExtraKind::Text => Value::Text(typed::line(words)?),
        ExtraKind::Number => Value::Dec(typed::number(words)?),
        ExtraKind::Date => Value::Date(typed::date(words, tx.today())?),
        ExtraKind::Choice(options) => {
            let mut options = options.iter();
            let found = options.find(|(id, _)| id.to_string() == words);
            let (id, _) = found.ok_or_else(|| Error::Invalid("없는 선택지입니다.".to_string()))?;
            Value::Ref(*id)
        }
    })
}

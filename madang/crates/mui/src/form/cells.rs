//! Values as inputs hold them, for the fields of a form and for the cells of its lines, and back.

use crate::a2ui::{LineCell, LineCellKind, Named, Ref};
use crate::spot::{options, target};
use crate::typed;
use mbase::{Dec, Error, Json, Res, text};
use mkernel::{Access, FieldDef, Kind, Tx, Value};
use std::collections::BTreeMap;

/// The request has room for the text, the marks before its line breaks, and what else is on the form.
const MOST_OF_A_FILE: usize = 256 * 1024;

/// The names of records that were looked up before. Lines name the same few again and again.
#[derive(Debug, Default)]
pub struct Names {
    known: BTreeMap<(String, i64), String>,
}

impl Names {
    /// See `Tx::name_of`.
    pub fn of(&mut self, tx: &mut Tx, model: &str, id: i64) -> Res<Ref> {
        let key = (model.to_string(), id);
        let label = match self.known.get(&key) {
            Some(label) => label.clone(),
            None => {
                let label = if tx.exists(model, id)? {
                    tx.name_of(model, id)?
                } else {
                    String::new()
                };
                self.known.insert(key, label.clone());
                label
            }
        };
        Ok(Ref {
            id: id.to_string(),
            label,
        })
    }
}

pub fn kind(field: &FieldDef) -> LineCellKind {
    match &field.kind {
        Kind::Id | Kind::Int | Kind::Dec { .. } => LineCellKind::Number,
        Kind::Money { .. } => LineCellKind::Money,
        Kind::Choice(_) => LineCellKind::Select,
        Kind::One { .. } => LineCellKind::Record,
        Kind::Links { .. } | Kind::Many { .. } => LineCellKind::Records,
        Kind::Bool => LineCellKind::Check,
        Kind::Text | Kind::LongText | Kind::Date | Kind::DateTime | Kind::Related { .. } => {
            LineCellKind::Text
        }
    }
}

pub fn write(tx: &mut Tx, names: &mut Names, field: &FieldDef, value: &Value) -> Res<LineCell> {
    Ok(match kind(field) {
        LineCellKind::Number | LineCellKind::Money => LineCell::Number(match value {
            Value::Dec(value) => Some(*value),
            Value::Int(value) => Some(Dec::from_int(*value)?),
            _ => None,
        }),
        LineCellKind::Check => LineCell::Check(*value == Value::Bool(true)),
        LineCellKind::Record => LineCell::Record(match value.as_ref_id() {
            Some(id) => names.of(tx, target(field)?, id)?,
            None => Ref::default(),
        }),
        LineCellKind::Records => {
            let mut records = Vec::new();
            for id in value.ids() {
                records.push(names.of(tx, target(field)?, *id)?);
            }
            LineCell::Records(records)
        }
        LineCellKind::Text | LineCellKind::Select => LineCell::Text(match value {
            Value::Text(value) => value.clone(),
            Value::Date(value) => value.to_string(),
            // Up to the minute, as the input for it wants it.
            Value::DateTime(value) => value.iso_in(tx.zone()).chars().take(16).collect(),
            _ => String::new(),
        }),
    })
}

/// What an input holds, as a value of the field. An error of the user has the words for the input.
pub fn read(tx: &mut Tx, field: &FieldDef, suffix: &str, sent: &Json) -> Res<Value> {
    match &field.kind {
        Kind::Bool => return sent.as_bool().map(Value::Bool).ok_or_else(unfit),
        Kind::One { to } => {
            let id = picked(tx, to, sent)?;
            return Ok(id.map_or(Value::Null, Value::Ref));
        }
        Kind::Links { to } => {
            let mut ids = Vec::new();
            for item in sent.as_arr().ok_or_else(unfit)? {
                ids.extend(picked(tx, to, item)?);
            }
            ids.sort();
            ids.dedup();
            return Ok(Value::Refs(ids));
        }
        _ => {}
    }
    let whole = sent.as_str().ok_or_else(unfit)?;
    let words = text::trim(whole);
    if words.is_empty() {
        return Ok(Value::Null);
    }
    let number = || typed::number(words.strip_suffix(suffix).unwrap_or(words));
    Ok(match &field.kind {
        Kind::Int => Value::Int(typed::whole(number()?)?),
        Kind::Dec { digits } => {
            let number = number()?;
            if number.round_digits(*digits)? != number {
                return Err(Error::Invalid(match digits {
                    0 => "소수점 없이 입력하십시오.".to_string(),
                    _ => format!("소수점 아래는 {digits}자리까지 쓸 수 있습니다."),
                }));
            }
            Value::Dec(number)
        }
        Kind::Money { .. } => Value::Dec(number()?),
        Kind::Date => Value::Date(typed::date(words, tx.today())?),
        Kind::DateTime => Value::DateTime(typed::datetime(words, tx.zone(), tx.today())?),
        Kind::Choice(_) => {
            if !options(field).iter().any(|(key, _)| key == words) {
                return Err(Error::Invalid("없는 선택지입니다.".to_string()));
            }
            Value::Text(words.to_string())
        }
        Kind::LongText => Value::Text(typed::lines(whole)?),
        _ => Value::Text(typed::line(words)?),
    })
}

/// The text of a file, letter by letter: somebody may compare its sum.
pub fn read_file(sent: &Json) -> Res<Value> {
    let text = sent.as_str().ok_or_else(unfit)?;
    if text.len() > MOST_OF_A_FILE {
        return Err(Error::Invalid(
            "파일은 256 KiB까지 올릴 수 있습니다.".to_string(),
        ));
    }
    Ok(match text {
        "" => Value::Null,
        text => Value::Text(text.to_string()),
    })
}

/// What an input holds although it is no value of the field, so that it stays as it was typed.
pub fn as_typed(sent: &Json) -> LineCell {
    let record = |json: &Json| {
        let text = |key: &str| {
            let found = json.get(key).and_then(|it| it.as_str());
            found.unwrap_or("").to_string()
        };
        Ref {
            id: text("id"),
            label: text("label"),
        }
    };
    match sent {
        Json::Obj(_) => LineCell::Record(record(sent)),
        Json::Arr(items) => LineCell::Records(items.iter().map(record).collect()),
        Json::Bool(value) => LineCell::Check(*value),
        _ => LineCell::Text(sent.as_str().unwrap_or("").to_string()),
    }
}

/// The cells of a line as the browser has them.
pub fn named(cells: &Json) -> Named<LineCell> {
    let cells = cells.as_obj().unwrap_or(&[]).iter();
    Named(
        cells
            .map(|(name, cell)| (name.clone(), as_typed(cell)))
            .collect(),
    )
}

/// Whether two inputs hold the same. The label of a record doesn't count.
pub fn is_same(one: &Json, other: &Json) -> bool {
    match (one, other) {
        (Json::Obj(_), Json::Obj(_)) => one.get("id") == other.get("id"),
        (Json::Arr(left), Json::Arr(right)) => {
            left.len() == right.len() && left.iter().zip(right).all(|(a, b)| is_same(a, b))
        }
        _ => one == other,
    }
}

/// The same words whether the record is gone or hidden from the user.
fn picked(tx: &mut Tx, model: &str, sent: &Json) -> Res<Option<i64>> {
    let refused = || Error::Invalid("고를 수 없는 항목입니다.".to_string());
    let id = sent
        .get("id")
        .and_then(|id| id.as_str())
        .ok_or_else(unfit)?;
    if id.is_empty() {
        return Ok(None);
    }
    let id: i64 = id.parse().map_err(|_| refused())?;
    if !tx.may_record(model, id, Access::Read)? {
        return Err(refused());
    }
    Ok(Some(id))
}

fn unfit() -> Error {
    Error::Invalid("입력을 읽을 수 없습니다.".to_string())
}

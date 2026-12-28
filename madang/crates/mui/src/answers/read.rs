use super::inputs::{AGAIN, KnownRows};
use crate::a2ui::Named;
use crate::blame::{self, Blame};
use crate::password::Secrets;
use crate::place::ReportPlace;
use crate::typed;
use crate::views::{Param, ParamKind};
use mbase::{Error, Json, Res};
use mkernel::{Access, Cmd, Domain, Input, Tx, Vals, Value};
use std::collections::BTreeSet;

/// The answers of a user, checked against the params. If there are errors, show them and do nothing else.
#[derive(Debug, Clone, Default)]
pub struct Read {
    pub vals: Vals,
    /// By the name of the param, for `paths::errors`.
    pub errors: Named<String>,
}

/// Reads what is at `paths::answers`. Records are checked against the rights of the user and the limit of the param.
pub fn read(tx: &mut Tx, params: &[Param], answers: &Json, secrets: &Secrets) -> Res<Read> {
    let mut out = Read::default();
    for param in params {
        if !is_shown(param, answers) {
            out.vals.put(&param.name, Value::Null);
            continue;
        }
        let result = match &param.kind {
            // `login` has checked it.
            ParamKind::CurrentPassword => continue,
            ParamKind::NewPassword => Ok(secrets
                .hash_of(&param.name)
                .map_or(Input::Value(Value::Null), |hash| {
                    Input::from(Value::Text(hash.to_string()))
                })),
            _ => {
                let answer = answers.get(&param.name).unwrap_or(&Json::Null);
                read_one(tx, param, answer)
            }
        };
        match result {
            Ok(value) => out.vals.put(&param.name, value),
            Err(Error::Invalid(text) | Error::NotFound(text)) => {
                out.errors.0.push((param.name.clone(), text));
            }
            Err(error @ Error::Overflow) => {
                let text = error.user_message();
                out.errors.0.push((param.name.clone(), text));
            }
            Err(error) => return Err(error),
        }
    }
    Ok(out)
}

/// See `Param::only_for`.
fn is_shown(param: &Param, answers: &Json) -> bool {
    param.only_for.as_ref().is_none_or(|(choice, wanted)| {
        let answer = answers.get(choice).and_then(|answer| answer.as_str());
        answer == Some(wanted.as_str())
    })
}

/// The inputs that an error of the action is about, for `paths::errors`.
pub fn blamed(params: &[Param], vals: &Vals, text: &str) -> Named<String> {
    let found = match blame::of(text) {
        Blame::Nobody => Vec::new(),
        Blame::Missing(names) => params
            .iter()
            .filter(|param| lacks_one_of(param, vals, &names))
            .map(|param| (param.name.clone(), blame::lacks(&param.label)))
            .collect(),
        Blame::Wrong(label) => {
            let is_meant = |param: &&Param| match &param.kind {
                ParamKind::Table(columns) => columns.iter().any(|column| column.label == label),
                _ => param.label == label,
            };
            let meant = params.iter().filter(is_meant);
            let marks = meant.map(|param| (param.name.clone(), text.to_string()));
            blame::only_one(marks.collect())
        }
    };
    Named(found)
}

/// Whether an input with one of these labels is empty, in some row at least if it is a column.
fn lacks_one_of(param: &Param, vals: &Vals, names: &[&str]) -> bool {
    if let ParamKind::Table(columns) = &param.kind {
        let rows = vals.rows(&param.name);
        return columns
            .iter()
            .any(|column| rows.iter().any(|row| lacks_one_of(column, row, names)));
    }
    names.contains(&param.label.as_str()) && vals.value(&param.name).is_empty()
}

/// Whether the tables still have the rows from `known_rows`, in their order. The program has prepared them and may trust
/// their ids, so nobody drops or swaps one, and a new one is split from one that may be split.
pub fn has_rows(answers: &Json, known: &[KnownRows]) -> bool {
    known.iter().all(|table| {
        let sent = answers.get(&table.table).and_then(|rows| rows.as_arr());
        let mut ids = table.ids.iter();
        let is_known = sent.unwrap_or(&[]).iter().all(|row| match origin(row) {
            Some(origin) => table.splits.iter().any(|id| id == origin),
            None => row.str("id").ok() == ids.next().map(|id| id.as_str()),
        });
        is_known && ids.next().is_none()
    })
}

/// The id of the row that this one was split from.
fn origin(row: &Json) -> Option<&str> {
    let origin = row.get("of").and_then(|of| of.as_str())?;
    (!origin.is_empty()).then_some(origin)
}

/// `read` for the answers in the address of a report. Those that aren't there get their default.
pub fn read_place(tx: &mut Tx, params: &[Param], place: &ReportPlace) -> Res<Read> {
    let mut given = Vec::new();
    let mut missing = Vec::new();
    for param in params {
        match place.params.iter().find(|(name, _)| *name == param.name) {
            Some((_, text)) => given.push((param.name.clone(), from_text(param, text))),
            None => missing.push(param),
        }
    }
    let mut out = read(tx, params, &Json::Obj(given), &Secrets::default())?;
    for param in missing {
        out.errors.0.retain(|(name, _)| *name != param.name);
        if let Some(value) = param.start(tx, &Vals::new())? {
            out.vals.put(&param.name, value);
        }
    }
    Ok(out)
}

fn from_text(param: &Param, text: &str) -> Json {
    let record = |id: &str| Json::obj(vec![("id", Json::from(id))]);
    match param.kind {
        ParamKind::Check => Json::Bool(text == "true"),
        ParamKind::Record { .. } => record(text),
        ParamKind::Records { .. } => Json::Arr(
            text.split(',')
                .filter(|id| !id.is_empty())
                .map(record)
                .collect(),
        ),
        _ => Json::from(text),
    }
}

fn read_one(tx: &mut Tx, param: &Param, answer: &Json) -> Res<Input> {
    if let ParamKind::Table(columns) = &param.kind {
        return read_table(tx, columns, answer);
    }
    let value = match param.kind {
        // Its sum counts, so not even a space is taken off.
        ParamKind::Download => Value::Text(answer.as_str().unwrap_or("").to_string()),
        _ => read_value(tx, param, answer)?,
    };
    if param.is_required && value.is_empty() {
        return Err(Error::Invalid(blame::lacks(&param.label)));
    }
    Ok(Input::Value(value))
}

fn read_value(tx: &mut Tx, param: &Param, answer: &Json) -> Res<Value> {
    let text = answer.as_str().unwrap_or("").trim();
    if text.is_empty()
        && matches!(
            param.kind,
            ParamKind::Number { .. } | ParamKind::Date | ParamKind::Choice(_)
        )
    {
        return Ok(Value::Null);
    }
    Ok(match &param.kind {
        ParamKind::Text => Value::Text(typed::line(text)?),
        ParamKind::Multiline => Value::Text(typed::lines(text)?),
        ParamKind::Number { digits: 0 } => Value::Int(typed::whole(typed::number(text)?)?),
        ParamKind::Number { digits } => {
            let number = typed::number(text)?;
            if number.round_digits(*digits)? != number {
                return Err(Error::Invalid(format!(
                    "소수점 아래는 {digits}자리까지 쓸 수 있습니다."
                )));
            }
            Value::Dec(number)
        }
        ParamKind::Date => Value::Date(typed::date(text, tx.today())?),
        ParamKind::Choice(options) => {
            if !options.iter().any(|(key, _)| key == text) {
                return Err(Error::Invalid("없는 선택지입니다.".to_string()));
            }
            Value::Text(text.to_string())
        }
        ParamKind::Check => Value::Bool(answer.as_bool().unwrap_or(false)),
        ParamKind::Record { model, limit } => match picked(answer)? {
            None => Value::Null,
            Some(id) => {
                must_fit(tx, model, id, limit)?;
                Value::Ref(id)
            }
        },
        ParamKind::Records { model, limit } => {
            let mut ids = BTreeSet::new();
            for item in answer.as_arr().unwrap_or(&[]) {
                if let Some(id) = picked(item)?
                    && ids.insert(id)
                {
                    must_fit(tx, model, id, limit)?;
                }
            }
            Value::Refs(ids.into_iter().collect())
        }
        ParamKind::Table(_)
        | ParamKind::Download
        | ParamKind::NewPassword
        | ParamKind::CurrentPassword => Value::Null,
    })
}

/// The same words whether the record is gone, hidden from the user or not among the choices.
fn must_fit(tx: &mut Tx, model: &str, id: i64, limit: &Domain) -> Res<()> {
    if tx.may_record(model, id, Access::Read)? && tx.matches(model, id, limit)? {
        return Ok(());
    }
    Err(Error::Invalid("고를 수 없는 항목입니다.".to_string()))
}

fn picked(answer: &Json) -> Res<Option<i64>> {
    let id = answer.get("id").and_then(|id| id.as_str()).unwrap_or("");
    if id.is_empty() {
        return Ok(None);
    }
    id.parse()
        .map(Some)
        .map_err(|_| Error::Invalid("고를 수 없는 항목입니다.".to_string()))
}

fn read_table(tx: &mut Tx, columns: &[Param], answer: &Json) -> Res<Input> {
    let mut rows = Vec::new();
    for line in answer.as_arr().unwrap_or(&[]) {
        let mut row = Vals::new();
        let id = match origin(line) {
            Some(origin) => origin,
            None => line.str("id")?,
        };
        let id = id.split(AGAIN).next().unwrap_or(id);
        if let Ok(id) = id.parse::<i64>() {
            row.put("id", id);
        }
        for column in columns {
            let cell = line
                .get("cells")
                .and_then(|cells| cells.get(&column.name))
                .unwrap_or(&Json::Null);
            row.put(&column.name, read_one(tx, column, cell)?);
        }
        rows.push(Cmd::Create(row));
    }
    Ok(Input::Lines(rows))
}

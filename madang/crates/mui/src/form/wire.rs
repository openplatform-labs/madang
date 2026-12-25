//! `Vals` as JSON, so that the browser can keep the state of a form. Every value is written with its type.

use mbase::{Date, DateTime, Dec, Error, Json, Res};
use mkernel::{Cmd, Input, Vals, Value};

/// Lines in lines, as deep as the kernel goes.
const MAX_DEPTH: usize = 8;

pub fn write(vals: &Vals) -> Json {
    let fields = vals.iter().map(|(name, input)| {
        let input = match input {
            Input::Value(value) => write_value(value),
            Input::Lines(commands) => tagged("lines", commands.iter().map(write_command).collect()),
        };
        (name.clone(), input)
    });
    Json::Obj(fields.collect())
}

pub fn read(json: &Json) -> Res<Vals> {
    read_vals(json, 0)
}

fn tagged(tag: &str, rest: Vec<Json>) -> Json {
    let mut all = vec![Json::from(tag)];
    all.extend(rest);
    Json::Arr(all)
}

fn write_value(value: &Value) -> Json {
    match value {
        Value::Null => Json::Null,
        Value::Bool(value) => Json::Bool(*value),
        Value::Int(value) => tagged("int", vec![number(*value)]),
        Value::Dec(value) => tagged("dec", vec![Json::from(*value)]),
        Value::Text(value) => Json::from(value.as_str()),
        Value::Date(value) => tagged("date", vec![Json::from(*value)]),
        Value::DateTime(value) => tagged("time", vec![number(value.secs())]),
        Value::Ref(id) => tagged("ref", vec![number(*id)]),
        Value::Refs(ids) => tagged("refs", ids.iter().map(|id| number(*id)).collect()),
    }
}

fn write_command(command: &Cmd) -> Json {
    match command {
        Cmd::Create(vals) => tagged("create", vec![write(vals)]),
        Cmd::Update(id, vals) => tagged("update", vec![number(*id), write(vals)]),
        Cmd::Delete(id) => tagged("delete", vec![number(*id)]),
        Cmd::Unlink(id) => tagged("unlink", vec![number(*id)]),
        Cmd::Link(id) => tagged("link", vec![number(*id)]),
        Cmd::Clear => tagged("clear", Vec::new()),
        Cmd::Set(ids) => tagged("set", ids.iter().map(|id| number(*id)).collect()),
    }
}

/// As text, since a number of JavaScript has only 53 bits.
fn number(value: i64) -> Json {
    Json::from(value.to_string())
}

fn read_vals(json: &Json, depth: usize) -> Res<Vals> {
    if depth > MAX_DEPTH {
        return Err(malformed());
    }
    let mut vals = Vals::new();
    for (name, value) in json.as_obj().ok_or_else(malformed)? {
        vals.put(name, read_input(value, depth)?);
    }
    Ok(vals)
}

fn read_input(json: &Json, depth: usize) -> Res<Input> {
    let (tag, rest) = match json {
        Json::Null => return Ok(Input::Value(Value::Null)),
        Json::Bool(value) => return Ok(Input::Value(Value::Bool(*value))),
        Json::Str(value) => return Ok(Input::Value(Value::Text(value.clone()))),
        other => split(other)?,
    };
    Ok(Input::Value(match (tag, rest) {
        ("int", [value]) => Value::Int(read_number(value)?),
        ("dec", [value]) => Value::Dec(Dec::parse(value.as_str().ok_or_else(malformed)?)?),
        ("date", [value]) => Value::Date(Date::parse(value.as_str().ok_or_else(malformed)?)?),
        ("time", [value]) => Value::DateTime(DateTime::from_secs(read_number(value)?)?),
        ("ref", [id]) => Value::Ref(read_number(id)?),
        ("refs", ids) => Value::Refs(read_numbers(ids)?),
        ("lines", commands) => {
            let below = depth.saturating_add(1);
            let commands: Res<Vec<Cmd>> = commands
                .iter()
                .map(|command| read_command(command, below))
                .collect();
            return Ok(Input::Lines(commands?));
        }
        _ => return Err(malformed()),
    }))
}

fn read_command(json: &Json, depth: usize) -> Res<Cmd> {
    Ok(match split(json)? {
        ("create", [vals]) => Cmd::Create(read_vals(vals, depth)?),
        ("update", [id, vals]) => Cmd::Update(read_number(id)?, read_vals(vals, depth)?),
        ("delete", [id]) => Cmd::Delete(read_number(id)?),
        ("unlink", [id]) => Cmd::Unlink(read_number(id)?),
        ("link", [id]) => Cmd::Link(read_number(id)?),
        ("clear", []) => Cmd::Clear,
        ("set", ids) => Cmd::Set(read_numbers(ids)?),
        _ => return Err(malformed()),
    })
}

fn split(json: &Json) -> Res<(&str, &[Json])> {
    let (tag, rest) = json
        .as_arr()
        .and_then(|all| all.split_first())
        .ok_or_else(malformed)?;
    Ok((tag.as_str().ok_or_else(malformed)?, rest))
}

fn read_number(json: &Json) -> Res<i64> {
    let text = json.as_str().ok_or_else(malformed)?;
    text.parse().map_err(|_| malformed())
}

fn read_numbers(all: &[Json]) -> Res<Vec<i64>> {
    all.iter().map(read_number).collect()
}

pub fn malformed() -> Error {
    Error::Invalid("화면의 내용을 읽을 수 없습니다. 문서를 다시 여십시오.".to_string())
}

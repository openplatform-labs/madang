//! How a value is written in PostgreSQL.

use crate::store::{Row, Seen};
use crate::value::Value;
use mbase::{Date, DateTime, Dec, Error, Res};

/// What a column keeps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Sort {
    Int,
    Bool,
    Dec,
    Text,
    Date,
    DateTime,
    One,
    Many,
}

impl Sort {
    pub fn of(stored: &str) -> Res<Sort> {
        Ok(match stored.split(' ').next().unwrap_or_default() {
            "int" => Sort::Int,
            "bool" => Sort::Bool,
            "dec" => Sort::Dec,
            "text" => Sort::Text,
            "date" => Sort::Date,
            "datetime" => Sort::DateTime,
            "one" => Sort::One,
            "many" => Sort::Many,
            other => return Err(Error::Bug(format!("no column for {other}"))),
        })
    }

    pub fn column(self) -> &'static str {
        match self {
            Sort::Int => "bigint not null",
            Sort::Bool => "boolean not null",
            Sort::Dec => "numeric(21,6) not null",
            Sort::Text => "text",
            Sort::Date => "date",
            Sort::DateTime => "timestamptz",
            Sort::One => "bigint",
            Sort::Many => "bigint[] not null",
        }
    }

    /// What a new column has in the records that are there, as `Kind::empty`.
    pub fn empty(self) -> &'static str {
        match self {
            Sort::Int | Sort::Dec => "0",
            Sort::Bool => "false",
            Sort::Many => "'{}'",
            _ => "null",
        }
    }

    pub fn cast(self) -> &'static str {
        self.column().trim_end_matches(" not null")
    }
}

/// `None` for `NULL`.
pub(super) fn text_of(value: Seen) -> Option<String> {
    Some(match value {
        Seen::Null => return None,
        Seen::Bool(value) => value.to_string(),
        Seen::Int(value) | Seen::Ref(value) => value.to_string(),
        Seen::Dec(value) => value.to_string(),
        Seen::Text(_) => value.text().to_string(),
        Seen::Date(value) => value.to_string(),
        Seen::DateTime(value) => value.to_string(),
        Seen::Refs(ids) => {
            let ids: Vec<String> = ids.to_vec().iter().map(|id| id.to_string()).collect();
            format!("{{{}}}", ids.join(","))
        }
    })
}

/// A line for `COPY`.
pub(super) fn put_line(out: &mut Vec<u8>, row: &Row) {
    for (place, value) in row.cells().enumerate() {
        if place > 0 {
            out.push(b'\t');
        }
        let Some(text) = text_of(value) else {
            out.extend_from_slice(b"\\N");
            continue;
        };
        for byte in text.bytes() {
            match byte {
                b'\\' => out.extend_from_slice(b"\\\\"),
                b'\t' => out.extend_from_slice(b"\\t"),
                b'\n' => out.extend_from_slice(b"\\n"),
                b'\r' => out.extend_from_slice(b"\\r"),
                other => out.push(other),
            }
        }
    }
    out.push(b'\n');
}

pub(super) fn value_of(sort: Sort, text: &str) -> Res<Value> {
    if text == "\\N" {
        return Ok(Value::Null);
    }
    Ok(match sort {
        Sort::Int => Value::Int(number(text)?),
        Sort::Bool => Value::Bool(text == "t"),
        Sort::Dec => Value::Dec(Dec::parse(text)?),
        Sort::Text => Value::Text(unescaped(text)?),
        Sort::Date => {
            let days = i32::try_from(number(text)?).map_err(|_| odd())?;
            Value::Date(Date::from_days(days)?)
        }
        Sort::DateTime => Value::DateTime(DateTime::from_secs(number(text)?)?),
        Sort::One => Value::Ref(number(text)?),
        Sort::Many => {
            let inside = text.trim_matches(['{', '}']);
            let ids = inside.split(',').filter(|id| !id.is_empty());
            Value::Refs(ids.map(number).collect::<Res<Vec<i64>>>()?)
        }
    })
}

fn unescaped(text: &str) -> Res<String> {
    if !text.contains('\\') {
        return Ok(text.to_string());
    }
    let mut plain = String::new();
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        if letter != '\\' {
            plain.push(letter);
            continue;
        }
        plain.push(match letters.next() {
            Some('\\') => '\\',
            Some('t') => '\t',
            Some('n') => '\n',
            Some('r') => '\r',
            Some('b') => '\u{8}',
            Some('f') => '\u{c}',
            Some('v') => '\u{b}',
            _ => return Err(odd()),
        });
    }
    Ok(plain)
}

pub(super) fn number(text: &str) -> Res<i64> {
    text.parse::<i64>().map_err(|_| odd())
}

pub(super) fn odd() -> Error {
    Error::Storage("PostgreSQL에 읽을 수 없는 자료가 있습니다.".to_string())
}

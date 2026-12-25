use super::Json;
use super::parse::number_length;
use std::fmt;
use std::slice;

/// An array or object that is partly written.
enum Open<'a> {
    Arr(slice::Iter<'a, Json>),
    Obj(slice::Iter<'a, (String, Json)>),
}

/// Compact JSON. It keeps its own stack, so depth can't overflow the thread's.
impl fmt::Display for Json {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut open: Vec<Open<'_>> = Vec::new();
        let mut value = self;
        loop {
            // True until an item follows another in the same array or object.
            let mut first = false;
            match value {
                Json::Null => f.write_str("null")?,
                Json::Bool(value) => write!(f, "{value}")?,
                Json::Int(value) => write!(f, "{value}")?,
                Json::Num(text) if is_number(text) => f.write_str(text)?,
                Json::Num(text) | Json::Str(text) => write_text(f, text)?,
                Json::Arr(items) => {
                    f.write_str("[")?;
                    open.push(Open::Arr(items.iter()));
                    first = true;
                }
                Json::Obj(fields) => {
                    f.write_str("{")?;
                    open.push(Open::Obj(fields.iter()));
                    first = true;
                }
            }
            value = match next_value(f, &mut open, first)? {
                Some(next) => next,
                None => return Ok(()),
            };
        }
    }
}

/// Closes what is finished and writes what comes before the next value. `None` once everything is closed.
fn next_value<'a>(
    f: &mut fmt::Formatter<'_>,
    open: &mut Vec<Open<'a>>,
    mut first: bool,
) -> Result<Option<&'a Json>, fmt::Error> {
    while let Some(innermost) = open.last_mut() {
        let (key, next, end) = match innermost {
            Open::Arr(items) => (None, items.next(), "]"),
            Open::Obj(fields) => match fields.next() {
                Some((key, value)) => (Some(key), Some(value), "}"),
                None => (None, None, "}"),
            },
        };
        if next.is_some() {
            if !first {
                f.write_str(",")?;
            }
            if let Some(key) = key {
                write_text(f, key)?;
                f.write_str(":")?;
            }
            return Ok(next);
        }
        f.write_str(end)?;
        open.pop();
        first = false;
    }
    Ok(None)
}

/// `Num` is public, so its text may be anything. Text that isn't a number is written as a string.
fn is_number(text: &str) -> bool {
    number_length(text).is_some_and(|(length, _)| length == text.len())
}

fn write_text(f: &mut fmt::Formatter<'_>, text: &str) -> fmt::Result {
    f.write_str("\"")?;
    let mut rest = text;
    while let Some(start) =
        rest.find(|character: char| character < ' ' || character == '"' || character == '\\')
    {
        f.write_str(rest.get(..start).unwrap_or(""))?;
        let mut tail = rest.get(start..).unwrap_or("").chars();
        match tail.next() {
            Some('"') => f.write_str("\\\"")?,
            Some('\\') => f.write_str("\\\\")?,
            Some('\n') => f.write_str("\\n")?,
            Some('\r') => f.write_str("\\r")?,
            Some('\t') => f.write_str("\\t")?,
            Some(control) => write!(f, "\\u{:04x}", u32::from(control))?,
            None => {}
        }
        rest = tail.as_str();
    }
    f.write_str(rest)?;
    f.write_str("\"")
}

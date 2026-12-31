//! The fingerprint of a record that must never change again, over its own fields and those of its lines.

use mbase::crypto::{sha256, to_hex};
use mbase::{Error, Res};
use mkernel::{Tx, Value};

/// A model, and the fields of it that are closed. The text is made of these names, so they stay as they are.
pub(crate) type Part = (&'static str, &'static [&'static str]);

/// The lines stand in `line_ids`.
pub(crate) fn fingerprint(tx: &mut Tx, id: i64, head: Part, line: Part) -> Res<String> {
    let mut text = String::new();
    describe(tx, head, id, &mut text)?;
    let mut lines = tx.links(head.0, id, "line_ids")?;
    lines.sort_unstable();
    for id in lines {
        describe(tx, line, id, &mut text)?;
    }
    Ok(to_hex(&sha256(text.as_bytes())))
}

/// Every text comes with its length, so that no two records are told alike.
fn describe(tx: &mut Tx, (model, names): Part, id: i64, out: &mut String) -> Res<()> {
    out.push_str(&id.to_string());
    for name in names {
        let value = match tx.get(model, id, name)? {
            Value::Null => String::new(),
            Value::Bool(value) => value.to_string(),
            Value::Int(value) => value.to_string(),
            Value::Dec(value) => value.to_string(),
            Value::Text(value) => value,
            Value::Date(value) => value.to_string(),
            Value::DateTime(value) => value.to_string(),
            Value::Ref(value) => value.to_string(),
            _ => return Err(Error::Bug(format!("{model}.{name} can't be sealed"))),
        };
        out.push_str(&format!("|{name}:{}={value}", value.len()));
    }
    out.push('\n');
    Ok(())
}

//! What a connector brings. The same thing may come any number of times, and counts once.

use super::Tx;
use super::messages::{MAX_BODY, MAX_LINE, is_line, is_text};
use crate::def::receiver::{Part, PartKind, Receiver};
use crate::domain::field;
use crate::vals;
use crate::vals::Vals;
use crate::value::Value;
use mbase::crypto::{sha256, to_hex};
use mbase::{Date, Error, Json, Res};

#[derive(Debug, Clone, PartialEq)]
pub enum Received {
    /// The document that came of it, now or the first time.
    Done { model: String, id: i64 },
    /// Something else came with this key before.
    Different,
}

impl Tx<'_> {
    /// Does what the module declares for `name`, unless it was done for this key already. The caller answers after the
    /// commit, so whoever gets no answer may send it again.
    pub fn receive(
        &mut self,
        connection: i64,
        name: &str,
        key: &str,
        parts: &Json,
    ) -> Res<Received> {
        let tasks = self.tasks_of(connection, "receive/")?;
        let receiver = self.reg.receivers.get(name);
        let Some(receiver) = receiver.filter(|_| tasks.iter().any(|task| task == name)) else {
            return Err(Error::Access(
                "이 연결에 허락하지 않은 일입니다.".to_string(),
            ));
        };
        if key.trim().is_empty() || !is_line(key) {
            return Err(Error::Invalid(format!(
                "'key'는 {MAX_LINE}자까지의 한 줄이어야 합니다."
            )));
        }
        let (vals, content) = read(receiver, parts)?;
        self.note_seen(connection)?;
        let before = field("key")
            .eq(key)
            .and(field("connection_id").eq(connection))
            .and(field("task").eq(name));
        let before = self.sudo(|tx| tx.find("mail.inbox", before))?;
        if let Some(before) = before {
            return self.sudo(|tx| {
                if tx.text("mail.inbox", before, "content")? != content {
                    return Ok(Received::Different);
                }
                Ok(Received::Done {
                    model: tx.text("mail.inbox", before, "model")?,
                    id: tx.int("mail.inbox", before, "res_id")?,
                })
            });
        }
        let was_receiving = std::mem::replace(&mut self.receiving, true);
        let done = self.op(|tx| tx.call_take(receiver.run, &vals));
        self.receiving = was_receiving;
        let (model, id) = done?;
        let vals = vals! {
            "connection_id" => connection,
            "task" => name,
            "key" => key,
            "content" => content,
            "model" => model.as_str(),
            "res_id" => id,
            "date" => self.now,
        };
        self.op(|tx| tx.sudo(|tx| tx.create("mail.inbox", vals)))?;
        Ok(Received::Done { model, id })
    }
}

/// The parts as the module gets them, and a hash of them that doesn't depend on how they were written.
fn read(receiver: &Receiver, parts: &Json) -> Res<(Vals, String)> {
    let given = parts
        .as_obj()
        .ok_or_else(|| Error::Invalid("'parts'를 읽을 수 없습니다.".to_string()))?;
    for (name, _) in given {
        if !receiver.parts.iter().any(|part| part.name == *name) {
            return Err(Error::Invalid(format!("'{name}': 받지 않는 항목입니다.")));
        }
    }
    let mut vals = Vals::new();
    let mut content = format!("{}\n", receiver.name);
    for part in &receiver.parts {
        let value = value(part, parts.get(&part.name).unwrap_or(&Json::Null))
            .ok_or_else(|| Error::Invalid(format!("'{}'을(를) 읽을 수 없습니다.", part.name)))?;
        if part.is_required && value.is_empty() {
            return Err(Error::Invalid(format!(
                "'{}'이(가) 비어 있습니다.",
                part.name
            )));
        }
        content.push_str(&format!("{}={value:?}\n", part.name));
        vals.put(&part.name, value);
    }
    Ok((vals, to_hex(&sha256(content.as_bytes()))))
}

fn value(part: &Part, given: &Json) -> Option<Value> {
    if given.is_null() {
        return Some(Value::Null);
    }
    match part.kind {
        PartKind::Line => given.as_str().filter(|it| is_line(it)).map(Value::from),
        PartKind::Text => given
            .as_str()
            .filter(|it| it.len() <= MAX_BODY && is_text(it))
            .map(Value::from),
        PartKind::Whole => given.as_int().map(Value::from),
        PartKind::Number => given.as_dec().map(Value::from),
        PartKind::YesNo => given.as_bool().map(Value::from),
        PartKind::Day => Date::parse(given.as_str()?).ok().map(Value::from),
    }
}

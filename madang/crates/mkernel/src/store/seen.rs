use super::code::Reader;
use crate::value::Value;
use mbase::{Date, DateTime, Dec};
use std::cmp::Ordering;

/// A value where it is kept, without a copy of its text or its ids. In the same order as `Value`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Seen<'r> {
    Null,
    Bool(bool),
    Int(i64),
    Dec(Dec),
    /// In UTF-8, whose bytes have the order of the text.
    Text(&'r [u8]),
    Date(Date),
    DateTime(DateTime),
    Ref(i64),
    Refs(Ids<'r>),
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Ids<'r> {
    /// How many there are and then each of them, as `put_value` writes them.
    Packed(&'r [u8]),
    List(&'r [i64]),
}

impl<'r> Seen<'r> {
    pub fn of(value: &'r Value) -> Seen<'r> {
        match value {
            Value::Null => Seen::Null,
            Value::Bool(value) => Seen::Bool(*value),
            Value::Int(value) => Seen::Int(*value),
            Value::Dec(value) => Seen::Dec(*value),
            Value::Text(text) => Seen::Text(text.as_bytes()),
            Value::Date(value) => Seen::Date(*value),
            Value::DateTime(value) => Seen::DateTime(*value),
            Value::Ref(id) => Seen::Ref(*id),
            Value::Refs(ids) => Seen::Refs(Ids::List(ids.as_slice())),
        }
    }

    pub fn value(&self) -> Value {
        match self {
            Seen::Null => Value::Null,
            Seen::Bool(value) => Value::Bool(*value),
            Seen::Int(value) => Value::Int(*value),
            Seen::Dec(value) => Value::Dec(*value),
            Seen::Text(_) => Value::Text(self.text().to_string()),
            Seen::Date(value) => Value::Date(*value),
            Seen::DateTime(value) => Value::DateTime(*value),
            Seen::Ref(id) => Value::Ref(*id),
            Seen::Refs(ids) => Value::Refs(ids.to_vec()),
        }
    }

    /// Empty for anything else. `Row::read` has checked that it is UTF-8.
    pub fn text(&self) -> &'r str {
        match self {
            Seen::Text(bytes) => std::str::from_utf8(bytes).unwrap_or(""),
            _ => "",
        }
    }

    /// As `Value::is_empty`.
    pub fn is_empty(&self) -> bool {
        match self {
            Seen::Null => true,
            Seen::Text(bytes) => bytes.is_empty(),
            Seen::Refs(ids) => ids.len() == 0,
            _ => false,
        }
    }

    pub fn as_ref_id(&self) -> Option<i64> {
        if let Seen::Ref(id) = self {
            Some(*id)
        } else {
            None
        }
    }

    /// The ids in a relation of any kind.
    pub fn ids(&self) -> Vec<i64> {
        match self {
            Seen::Ref(id) => vec![*id],
            Seen::Refs(ids) => ids.to_vec(),
            _ => Vec::new(),
        }
    }
}

impl Ids<'_> {
    pub fn len(&self) -> usize {
        match self {
            Ids::Packed(bytes) => Reader::new(bytes).next_len().unwrap_or(0),
            Ids::List(ids) => ids.len(),
        }
    }

    pub fn to_vec(self) -> Vec<i64> {
        match self {
            Ids::Packed(bytes) => {
                let mut reader = Reader::new(bytes);
                let count = reader.next_len().unwrap_or(0);
                (0..count).map_while(|_| reader.next_int()).collect()
            }
            Ids::List(ids) => ids.to_vec(),
        }
    }
}

impl PartialEq for Ids<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.to_vec() == other.to_vec()
    }
}

impl Eq for Ids<'_> {}

impl PartialOrd for Ids<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Ids<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.to_vec().cmp(&other.to_vec())
    }
}

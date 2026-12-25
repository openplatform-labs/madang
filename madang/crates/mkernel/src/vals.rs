use crate::value::Value;
use mbase::{Date, DateTime, Dec, Error, Res};
use std::collections::BTreeMap;

/// Field values to write, and the arguments of an action. Usually built with `vals!`.
#[derive(Debug, Clone, Default)]
pub struct Vals {
    entries: BTreeMap<String, Input>,
}

impl PartialEq for Vals {
    fn eq(&self, other: &Vals) -> bool {
        self.entries.iter().eq(other.entries.iter())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    Value(Value),
    /// Changes to the records behind a one2many or many2many.
    Lines(Vec<Cmd>),
}

/// One change to a one2many or many2many.
#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    /// Makes a record and links it.
    Create(Vals),
    /// Writes a record that is linked.
    Update(i64, Vals),
    /// Deletes a record that is linked.
    Delete(i64),
    /// Takes a record off. A one2many line that can't live without its parent is deleted.
    Unlink(i64),
    /// Adds an existing record. A one2many line moves here from its old parent.
    Link(i64),
    /// Unlinks all.
    Clear,
    /// Links exactly these and unlinks the others.
    Set(Vec<i64>),
}

/// `vals! { "name" => "책상", "qty" => 3 }`
#[macro_export]
macro_rules! vals {
    ($($name:expr => $value:expr),* $(,)?) => {
        $crate::Vals::new()$(.set($name, $value))*
    };
}

impl Vals {
    pub fn new() -> Vals {
        Vals::default()
    }

    pub fn set<V: Into<Input>>(mut self, name: &str, value: V) -> Vals {
        self.put(name, value);
        self
    }

    pub fn put<V: Into<Input>>(&mut self, name: &str, value: V) {
        self.entries.insert(name.to_string(), value.into());
    }

    pub fn has(&self, name: &str) -> bool {
        self.entries.contains_key(name)
    }

    pub fn get(&self, name: &str) -> Option<&Input> {
        self.entries.get(name)
    }

    pub fn take(&mut self, name: &str) -> Option<Input> {
        self.entries.remove(name)
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn iter(&self) -> std::collections::btree_map::Iter<'_, String, Input> {
        self.entries.iter()
    }

    pub(crate) fn into_entries(self) -> BTreeMap<String, Input> {
        self.entries
    }

    /// The value, or `Null` if it isn't there.
    pub fn value(&self, name: &str) -> Value {
        match self.entries.get(name) {
            Some(Input::Value(value)) => value.clone(),
            _ => Value::Null,
        }
    }

    /// A required decimal. This and the next ones are for the arguments of an action.
    pub fn dec(&self, name: &str) -> Res<Dec> {
        match self.value(name) {
            Value::Dec(value) => Ok(value),
            Value::Int(value) => Dec::from_int(value),
            _ => Err(missing(name)),
        }
    }

    pub fn int(&self, name: &str) -> Res<i64> {
        match self.value(name) {
            Value::Int(value) => Ok(value),
            _ => Err(missing(name)),
        }
    }

    pub fn flag(&self, name: &str) -> bool {
        self.value(name) == Value::Bool(true)
    }

    /// Empty if it isn't there.
    pub fn text(&self, name: &str) -> String {
        match self.value(name) {
            Value::Text(value) => value,
            _ => String::new(),
        }
    }

    pub fn date(&self, name: &str) -> Res<Date> {
        match self.value(name) {
            Value::Date(value) => Ok(value),
            _ => Err(missing(name)),
        }
    }

    pub fn datetime(&self, name: &str) -> Res<DateTime> {
        match self.value(name) {
            Value::DateTime(value) => Ok(value),
            _ => Err(missing(name)),
        }
    }

    /// The id of a chosen record.
    pub fn link(&self, name: &str) -> Res<i64> {
        match self.value(name) {
            Value::Ref(id) | Value::Int(id) => Ok(id),
            _ => Err(missing(name)),
        }
    }

    /// The rows of a table in a dialog, each given as `Cmd::Create`.
    pub fn rows(&self, name: &str) -> Vec<&Vals> {
        let Some(Input::Lines(commands)) = self.entries.get(name) else {
            return Vec::new();
        };
        let mut rows = Vec::new();
        for command in commands {
            if let Cmd::Create(row) = command {
                rows.push(row);
            }
        }
        rows
    }
}

fn missing(name: &str) -> Error {
    Error::Invalid(format!("필요한 값이 없거나 형식이 다릅니다: {name}"))
}

impl From<Value> for Input {
    fn from(value: Value) -> Input {
        Input::Value(value)
    }
}

impl From<Vec<Cmd>> for Input {
    fn from(commands: Vec<Cmd>) -> Input {
        Input::Lines(commands)
    }
}

macro_rules! input_from {
    ($($kind:ty),*) => {
        $(impl From<$kind> for Input {
            fn from(value: $kind) -> Input {
                Input::Value(Value::from(value))
            }
        })*
    };
}

input_from!(
    bool,
    i32,
    i64,
    usize,
    Dec,
    &str,
    String,
    &String,
    Date,
    DateTime,
    Vec<i64>,
    &[i64],
    Option<i64>,
    Option<Dec>,
    Option<String>,
    Option<Date>,
    Option<DateTime>
);

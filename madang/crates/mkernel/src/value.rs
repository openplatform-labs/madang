use mbase::{Date, DateTime, Dec};

/// The value of one field. Truth values and numbers are never `Null`; empty text always is.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Value {
    #[default]
    Null,
    Bool(bool),
    Int(i64),
    Dec(Dec),
    Text(String),
    Date(Date),
    DateTime(DateTime),
    /// The id of the record that a many2one points to.
    Ref(i64),
    /// The ids behind a one2many or many2many.
    Refs(Vec<i64>),
}

impl Value {
    /// Nothing chosen or typed. `false` and `0` are values.
    pub fn is_empty(&self) -> bool {
        match self {
            Value::Null => true,
            Value::Text(text) => text.is_empty(),
            Value::Refs(ids) => ids.is_empty(),
            _ => false,
        }
    }

    pub fn as_ref_id(&self) -> Option<i64> {
        if let Value::Ref(id) = self {
            Some(*id)
        } else {
            None
        }
    }

    /// The ids in a relation of any kind.
    pub fn ids(&self) -> &[i64] {
        match self {
            Value::Ref(id) => std::slice::from_ref(id),
            Value::Refs(ids) => ids.as_slice(),
            _ => &[],
        }
    }
}

impl From<bool> for Value {
    fn from(value: bool) -> Value {
        Value::Bool(value)
    }
}

impl From<i32> for Value {
    fn from(value: i32) -> Value {
        Value::Int(i64::from(value))
    }
}

/// Also how a record is chosen: a many2one takes an id.
impl From<i64> for Value {
    fn from(value: i64) -> Value {
        Value::Int(value)
    }
}

/// For how many there are of something.
impl From<usize> for Value {
    fn from(value: usize) -> Value {
        Value::Int(i64::try_from(value).unwrap_or(i64::MAX))
    }
}

impl From<Dec> for Value {
    fn from(value: Dec) -> Value {
        Value::Dec(value)
    }
}

impl From<&str> for Value {
    fn from(value: &str) -> Value {
        Value::Text(value.to_string())
    }
}

impl From<String> for Value {
    fn from(value: String) -> Value {
        Value::Text(value)
    }
}

impl From<&String> for Value {
    fn from(value: &String) -> Value {
        Value::Text(value.clone())
    }
}

impl From<Date> for Value {
    fn from(value: Date) -> Value {
        Value::Date(value)
    }
}

impl From<DateTime> for Value {
    fn from(value: DateTime) -> Value {
        Value::DateTime(value)
    }
}

impl From<Vec<i64>> for Value {
    fn from(value: Vec<i64>) -> Value {
        Value::Refs(value)
    }
}

impl From<&[i64]> for Value {
    fn from(value: &[i64]) -> Value {
        Value::Refs(value.to_vec())
    }
}

/// `None` clears the field.
impl From<Option<i64>> for Value {
    fn from(value: Option<i64>) -> Value {
        value.map_or(Value::Null, Value::Int)
    }
}

impl From<Option<Dec>> for Value {
    fn from(value: Option<Dec>) -> Value {
        value.map_or(Value::Null, Value::Dec)
    }
}

impl From<Option<String>> for Value {
    fn from(value: Option<String>) -> Value {
        value.map_or(Value::Null, Value::Text)
    }
}

impl From<Option<Date>> for Value {
    fn from(value: Option<Date>) -> Value {
        value.map_or(Value::Null, Value::Date)
    }
}

impl From<Option<DateTime>> for Value {
    fn from(value: Option<DateTime>) -> Value {
        value.map_or(Value::Null, Value::DateTime)
    }
}

use crate::value::Value;
use mbase::{Dec, Error, Res};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// Only the automatic field `id`.
    Id,
    Bool,
    Int,
    /// Rounded to this many digits, at most 6.
    Dec {
        digits: usize,
    },
    /// Rounded to the `rounding` of the currency in this field.
    Money {
        currency: String,
    },
    Text,
    LongText,
    Date,
    DateTime,
    /// One of these, as `(key, label)` in their order.
    Choice(Vec<(String, String)>),
    One {
        to: String,
    },
    /// The records of `to` whose field `inverse` points here. `inverse` is a many2one or a many2many.
    Many {
        to: String,
        inverse: String,
    },
    Links {
        to: String,
    },
    /// Takes the kind of the field at the end of this path.
    Related {
        path: String,
    },
}

impl Kind {
    pub fn is_x2many(&self) -> bool {
        matches!(self, Kind::Many { .. } | Kind::Links { .. })
    }

    pub fn is_relation(&self) -> bool {
        self.is_x2many() || matches!(self, Kind::One { .. })
    }

    pub fn is_text(&self) -> bool {
        matches!(self, Kind::Text | Kind::LongText)
    }

    pub fn is_number(&self) -> bool {
        matches!(
            self,
            Kind::Id | Kind::Int | Kind::Dec { .. } | Kind::Money { .. }
        )
    }

    /// The value of an empty field.
    pub fn empty(&self) -> Value {
        match self {
            Kind::Id | Kind::Int => Value::Int(0),
            Kind::Bool => Value::Bool(false),
            Kind::Dec { .. } | Kind::Money { .. } => Value::Dec(Dec::ZERO),
            Kind::Many { .. } | Kind::Links { .. } => Value::Refs(Vec::new()),
            _ => Value::Null,
        }
    }

    /// The value as this field keeps it. Money isn't rounded here, since that takes its currency.
    pub(crate) fn accept(&self, value: Value) -> Res<Value> {
        Ok(match (self, value) {
            (_, Value::Null) => self.empty(),
            (Kind::Bool, Value::Bool(value)) => Value::Bool(value),
            (Kind::Id, Value::Int(value)) => Value::Int(value),
            (Kind::Int, Value::Int(value)) => {
                // One number that is too large to be added up would spoil every report.
                Dec::from_int(value)?;
                Value::Int(value)
            }
            (Kind::Dec { digits }, Value::Dec(value)) => Value::Dec(value.round_digits(*digits)?),
            (Kind::Dec { .. } | Kind::Money { .. }, Value::Int(value)) => {
                Value::Dec(Dec::from_int(value)?)
            }
            (Kind::Money { .. }, Value::Dec(value)) => Value::Dec(value),
            (Kind::Text | Kind::LongText | Kind::Choice(_), Value::Text(text))
                if text.is_empty() =>
            {
                Value::Null
            }
            // PostgreSQL can't keep it.
            (Kind::Text | Kind::LongText, Value::Text(text)) if text.contains('\0') => {
                return Err(Error::Invalid(
                    "글에 쓸 수 없는 문자가 있습니다.".to_string(),
                ));
            }
            (Kind::Text | Kind::LongText, Value::Text(text)) => Value::Text(text),
            (Kind::Choice(options), Value::Text(key)) => {
                if !options.iter().any(|(known, _)| *known == key) {
                    return Err(Error::Invalid(format!("고를 수 없는 값입니다: {key}")));
                }
                Value::Text(key)
            }
            (Kind::Date, Value::Date(value)) => Value::Date(value),
            (Kind::DateTime, Value::DateTime(value)) => Value::DateTime(value),
            (Kind::One { .. }, Value::Int(id) | Value::Ref(id)) => Value::Ref(id),
            (Kind::Many { .. } | Kind::Links { .. }, Value::Refs(mut ids)) => {
                ids.sort();
                ids.dedup();
                Value::Refs(ids)
            }
            (_, other) => {
                return Err(Error::Bug(format!("{other:?} does not fit {self:?}")));
            }
        })
    }

    /// What the files say about a field. A field whose name stays may only change within the same text.
    pub(crate) fn storage(&self) -> String {
        match self {
            Kind::Id | Kind::Int => "int".to_string(),
            Kind::Bool => "bool".to_string(),
            Kind::Dec { .. } | Kind::Money { .. } => "dec".to_string(),
            Kind::Text | Kind::LongText | Kind::Choice(_) => "text".to_string(),
            Kind::Date => "date".to_string(),
            Kind::DateTime => "datetime".to_string(),
            Kind::One { to } => format!("one {to}"),
            Kind::Many { to, .. } | Kind::Links { to } => format!("many {to}"),
            Kind::Related { path } => format!("related {path}"),
        }
    }
}

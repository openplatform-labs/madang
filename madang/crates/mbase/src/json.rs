mod parse;
mod write;

use crate::date::Date;
use crate::datetime::DateTime;
use crate::dec::Dec;
use crate::error::{Error, Res};

pub use parse::{MAX_BYTES, MAX_DEPTH};

/// Objects keep the order of their fields, and equality compares it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Json {
    Null,
    Bool(bool),
    Int(i64),
    /// The source text of a number that isn't an `i64`: a fraction, an exponent or a larger integer.
    Num(String),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    /// Refuses text over `MAX_BYTES`, nesting over `MAX_DEPTH` and repeated keys.
    pub fn parse(text: &str) -> Res<Json> {
        parse::parse(text)
    }

    pub fn obj(fields: Vec<(&str, Json)>) -> Json {
        Json::Obj(
            fields
                .into_iter()
                .map(|(key, value)| (key.to_string(), value))
                .collect(),
        )
    }

    /// The field of an object. It walks the fields in order, so it suits small objects.
    pub fn get(&self, key: &str) -> Option<&Json> {
        self.as_obj()?
            .iter()
            .find(|(name, _)| name.as_str() == key)
            .map(|(_, value)| value)
    }

    /// Follows a JSON Pointer (RFC 6901): `/rec/lines/0/qty`. The empty pointer is the value itself.
    pub fn path(&self, pointer: &str) -> Option<&Json> {
        if pointer.is_empty() {
            return Some(self);
        }
        let mut found = self;
        for token in pointer.strip_prefix('/')?.split('/') {
            found = match found {
                Json::Arr(items) => items.get(array_index(token)?)?,
                Json::Obj(_) => found.get(&token.replace("~1", "/").replace("~0", "~"))?,
                _ => return None,
            };
        }
        Some(found)
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Json::Null)
    }

    pub fn as_bool(&self) -> Option<bool> {
        if let Json::Bool(value) = self {
            Some(*value)
        } else {
            None
        }
    }

    pub fn as_int(&self) -> Option<i64> {
        if let Json::Int(value) = self {
            Some(*value)
        } else {
            None
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        if let Json::Str(value) = self {
            Some(value.as_str())
        } else {
            None
        }
    }

    pub fn as_arr(&self) -> Option<&[Json]> {
        if let Json::Arr(items) = self {
            Some(items.as_slice())
        } else {
            None
        }
    }

    pub fn as_obj(&self) -> Option<&[(String, Json)]> {
        if let Json::Obj(fields) = self {
            Some(fields.as_slice())
        } else {
            None
        }
    }

    /// The decimal in a string or a number without an exponent.
    pub fn as_dec(&self) -> Option<Dec> {
        match self {
            Json::Int(value) => Dec::from_int(*value).ok(),
            Json::Num(text) | Json::Str(text) => Dec::parse(text).ok(),
            _ => None,
        }
    }

    /// The required boolean field `key`. This and the next four give `Invalid` if it is missing or has another type.
    pub fn bool(&self, key: &str) -> Res<bool> {
        self.get(key)
            .and_then(|value| value.as_bool())
            .ok_or_else(|| bad_field(key))
    }

    pub fn int(&self, key: &str) -> Res<i64> {
        self.get(key)
            .and_then(|value| value.as_int())
            .ok_or_else(|| bad_field(key))
    }

    pub fn str(&self, key: &str) -> Res<&str> {
        self.get(key)
            .and_then(|value| value.as_str())
            .ok_or_else(|| bad_field(key))
    }

    pub fn arr(&self, key: &str) -> Res<&[Json]> {
        self.get(key)
            .and_then(|value| value.as_arr())
            .ok_or_else(|| bad_field(key))
    }

    pub fn dec(&self, key: &str) -> Res<Dec> {
        self.get(key)
            .and_then(|value| value.as_dec())
            .ok_or_else(|| bad_field(key))
    }
}

impl From<bool> for Json {
    fn from(value: bool) -> Json {
        Json::Bool(value)
    }
}

impl From<i64> for Json {
    fn from(value: i64) -> Json {
        Json::Int(value)
    }
}

impl From<&str> for Json {
    fn from(value: &str) -> Json {
        Json::Str(value.to_string())
    }
}

impl From<String> for Json {
    fn from(value: String) -> Json {
        Json::Str(value)
    }
}

impl From<Vec<Json>> for Json {
    fn from(items: Vec<Json>) -> Json {
        Json::Arr(items)
    }
}

/// A string, since a JSON number may lose digits in the browser.
impl From<Dec> for Json {
    fn from(value: Dec) -> Json {
        Json::Str(value.to_string())
    }
}

impl From<Date> for Json {
    fn from(value: Date) -> Json {
        Json::Str(value.to_string())
    }
}

impl From<DateTime> for Json {
    fn from(value: DateTime) -> Json {
        Json::Str(value.to_string())
    }
}

/// RFC 6901 allows no sign and no leading zero.
fn array_index(token: &str) -> Option<usize> {
    let plain = token == "0" || !token.starts_with('0');
    if plain && token.bytes().all(|byte| byte.is_ascii_digit()) {
        token.parse().ok()
    } else {
        None
    }
}

fn bad_field(key: &str) -> Error {
    Error::Invalid(format!("요청에 필요한 값이 없거나 형식이 다릅니다: {key}"))
}

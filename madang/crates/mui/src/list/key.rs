//! Values as ids: of a group, of a column of a board, of a part of a chart. The browser sends them back, and they are
//! only ever compared with the ids of what is there. None of them is read as a value.

use mkernel::Value;

/// What a group without a value is called.
pub const EMPTY: &str = "없음";

/// Empty if there is no value.
pub fn key_of(value: &Value) -> String {
    match value {
        Value::Null | Value::Refs(_) => String::new(),
        Value::Bool(value) => value.to_string(),
        Value::Int(value) | Value::Ref(value) => value.to_string(),
        Value::Dec(value) => value.to_string(),
        Value::Text(value) => value.clone(),
        Value::Date(value) => value.to_string(),
        Value::DateTime(value) => value.to_string(),
    }
}

pub fn label_or_empty(label: &str) -> String {
    if label.is_empty() {
        return EMPTY.to_string();
    }
    label.to_string()
}

//! Conditions on values that aren't saved: `Item::when`, `Item::readonly_when` and the like. They mean the same as in a
//! search of the kernel.

use crate::spot::{spot, target};
use mbase::text::Needle;
use mbase::{Dec, Error, Res};
use mkernel::{Domain, FieldDef, Kind, Op, Operand, Tx, Value};
use std::collections::BTreeMap;

/// The values of a form or of one of its lines by their paths.
pub type Values = BTreeMap<String, Value>;

/// Whether the values of a form or a line meet a condition. The start-up check has refused what can't be tested here.
/// `values` has every path of the condition, see `paths_of`.
pub fn holds(tx: &mut Tx, model: &str, condition: &Domain, values: &Values) -> Res<bool> {
    match condition {
        Domain::All => Ok(true),
        Domain::Nothing => Ok(false),
        Domain::Not(inner) => Ok(!holds(tx, model, inner, values)?),
        Domain::Trusted(inner) => holds(tx, model, inner, values),
        Domain::And(parts) => {
            for part in parts {
                if !holds(tx, model, part, values)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        Domain::Or(parts) => {
            for part in parts {
                if holds(tx, model, part, values)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        Domain::Test { path, op, value } => {
            let found = values
                .get(path)
                .ok_or_else(|| Error::Bug(format!("{path}의 값 없이 조건을 봅니다.")))?;
            test(tx, model, path, *op, value, found)
        }
        Domain::Exists { path, .. } | Domain::Allowed { path, .. } => Err(unfit(path)),
    }
}

/// The paths that a condition tests. A form asks the kernel for them together with its fields.
pub fn paths_of(condition: &Domain) -> Vec<String> {
    match condition {
        Domain::All | Domain::Nothing => Vec::new(),
        Domain::Not(inner) | Domain::Trusted(inner) => paths_of(inner),
        Domain::And(parts) | Domain::Or(parts) => parts.iter().flat_map(paths_of).collect(),
        Domain::Test { path, .. } | Domain::Exists { path, .. } | Domain::Allowed { path, .. } => {
            vec![path.clone()]
        }
    }
}

fn test(
    tx: &mut Tx,
    model: &str,
    path: &str,
    op: Op,
    operand: &Operand,
    found: &Value,
) -> Res<bool> {
    let field = spot(tx.registry(), model, path)?.field;
    let limits = operands(tx, path, operand)?;
    if matches!(op, Op::Contains | Op::StartsWith) {
        let texts = texts(tx, field, found)?;
        let wanted = match limits.first() {
            Some(Value::Text(wanted)) => wanted.as_str(),
            _ => "",
        };
        if op == Op::StartsWith {
            return Ok(texts.iter().any(|text| text.starts_with(wanted)));
        }
        let needle = Needle::new(wanted);
        return Ok(texts.iter().any(|text| needle.is_in(text)));
    }
    if field.kind.is_x2many() {
        let is_one_of = |limit: &Value| match limit {
            Value::Int(id) | Value::Ref(id) => found.ids().contains(id),
            _ => limit.is_empty() && found.is_empty(),
        };
        return Ok(op == Op::In && limits.iter().any(is_one_of));
    }
    let kind = &field.kind;
    let found = match found {
        Value::Null => kind.empty(),
        value => value.clone(),
    };
    if op == Op::In {
        for limit in &limits {
            let limit = match limit {
                Value::Null => kind.empty(),
                limit => same_kind(kind, limit)?,
            };
            if limit == found {
                return Ok(true);
            }
        }
        return Ok(false);
    }
    let limit = same_kind(kind, limits.first().unwrap_or(&Value::Null))?;
    // Nothing is above or below an empty value.
    if found == Value::Null || limit == Value::Null {
        return Ok(false);
    }
    match op {
        Op::Less => Ok(found < limit),
        Op::LessOrEqual => Ok(found <= limit),
        Op::Greater => Ok(found > limit),
        Op::GreaterOrEqual => Ok(found >= limit),
        _ => Err(unfit(path)),
    }
}

fn operands(tx: &Tx, path: &str, operand: &Operand) -> Res<Vec<Value>> {
    Ok(match operand {
        Operand::Value(value) => vec![value.clone()],
        Operand::OneOf(values) => values.clone(),
        Operand::Me => vec![Value::Int(tx.uid())],
        Operand::MyCompany => vec![tx.company().map_or(Value::Null, Value::Int)],
        Operand::MyCompanies => tx.companies().iter().map(|id| Value::Int(*id)).collect(),
        Operand::Today => vec![Value::Date(tx.today())],
        Operand::Now => vec![Value::DateTime(tx.now())],
        Operand::This(_) => return Err(unfit(path)),
    })
}

/// Conditions write whole numbers for decimals and for records.
fn same_kind(kind: &Kind, value: &Value) -> Res<Value> {
    Ok(match (kind, value) {
        (Kind::Dec { .. } | Kind::Money { .. }, Value::Int(value)) => {
            Value::Dec(Dec::from_int(*value)?)
        }
        (Kind::One { .. }, Value::Int(id)) => Value::Ref(*id),
        (_, Value::Text(text)) if text.is_empty() => Value::Null,
        (_, value) => value.clone(),
    })
}

/// What a search for words looks through: the text itself, or the titles of the records that a relation leads to.
fn texts(tx: &mut Tx, field: &FieldDef, value: &Value) -> Res<Vec<String>> {
    let mut texts = Vec::new();
    if let Value::Text(text) = value {
        texts.push(text.clone());
    }
    for id in value.ids() {
        texts.push(tx.name_of(target(field)?, *id)?);
    }
    if texts.is_empty() && !field.kind.is_x2many() {
        texts.push(String::new());
    }
    Ok(texts)
}

fn unfit(path: &str) -> Error {
    Error::Bug(format!("{path}의 조건은 폼에서 볼 수 없습니다."))
}

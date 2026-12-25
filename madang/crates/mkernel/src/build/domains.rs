//! Finds mistakes in a condition at start-up, before a search or an access check meets them.

use crate::def::kind::Kind;
use crate::def::registry::{FieldDef, FieldNo, ModelNo, Registry};
use crate::domain::{Domain, Op, Operand};
use crate::value::Value;
use mbase::{Error, Res};

/// The records that a condition is on, and the model whose fields `this` may name.
#[derive(Clone, Copy)]
pub(super) struct Place {
    pub model: ModelNo,
    pub this: Option<ModelNo>,
}

pub(super) fn check(reg: &Registry, place: Place, domain: &Domain) -> Res<()> {
    match domain {
        Domain::All | Domain::Nothing => Ok(()),
        Domain::Not(inner) | Domain::Trusted(inner) => check(reg, place, inner),
        Domain::And(parts) | Domain::Or(parts) => {
            parts.iter().try_for_each(|part| check(reg, place, part))
        }
        Domain::Test { path, op, value } => {
            let last = last_step(reg, place.model, path)?;
            check_operand(reg, place, last, *op, value)
        }
        Domain::Exists { path, inside } => {
            let model = reg.target_of(last_step(reg, place.model, path)?)?;
            check(reg, Place { model, ..place }, inside)
        }
        Domain::Allowed { path, .. } => reg
            .target_of(last_step(reg, place.model, path)?)
            .map(|_| ()),
    }
}

/// Everything that a condition looks at, as paths from the model. Refuses what can change without a write to one of
/// these: who asks, what time it is, and whole trees.
pub(super) fn paths(reg: &Registry, model: ModelNo, domain: &Domain) -> Res<Vec<Vec<FieldNo>>> {
    match domain {
        Domain::All | Domain::Nothing => Ok(Vec::new()),
        Domain::Not(inner) | Domain::Trusted(inner) => paths(reg, model, inner),
        Domain::And(parts) | Domain::Or(parts) => {
            let mut found = Vec::new();
            for part in parts {
                found.extend(paths(reg, model, part)?);
            }
            Ok(found)
        }
        Domain::Test {
            path,
            op: Op::In | Op::Less | Op::LessOrEqual | Op::Greater | Op::GreaterOrEqual,
            value: Operand::Value(_) | Operand::OneOf(_),
        } => Ok(vec![reg.walk(model, path)?]),
        Domain::Exists { path, inside } => {
            let way = reg.walk(model, path)?;
            let target = reg.target_of(last_step(reg, model, path)?)?;
            let mut found = vec![way.clone()];
            for below in paths(reg, target, inside)? {
                found.push(way.iter().chain(below.iter()).copied().collect());
            }
            Ok(found)
        }
        Domain::Test { .. } | Domain::Allowed { .. } => Err(Error::Bug(
            "unique_when에는 레코드의 값만으로 정해지는 조건만 쓸 수 있습니다.".to_string(),
        )),
    }
}

/// The models whose access rules decide with a condition.
pub(super) fn asked_models(reg: &Registry, model: ModelNo, domain: &Domain) -> Res<Vec<ModelNo>> {
    match domain {
        Domain::Not(inner) | Domain::Trusted(inner) => asked_models(reg, model, inner),
        Domain::And(parts) | Domain::Or(parts) => {
            let mut found = Vec::new();
            for part in parts {
                found.extend(asked_models(reg, model, part)?);
            }
            Ok(found)
        }
        Domain::Exists { path, inside } => {
            asked_models(reg, reg.target_of(last_step(reg, model, path)?)?, inside)
        }
        Domain::Allowed { path, .. } => Ok(vec![reg.target_of(last_step(reg, model, path)?)?]),
        Domain::All | Domain::Nothing | Domain::Test { .. } => Ok(Vec::new()),
    }
}

/// The names of the fields that `this` stands for.
pub(super) fn this_names(domain: &Domain) -> Vec<String> {
    match domain {
        Domain::Not(inner) | Domain::Trusted(inner) | Domain::Exists { inside: inner, .. } => {
            this_names(inner)
        }
        Domain::And(parts) | Domain::Or(parts) => parts.iter().flat_map(this_names).collect(),
        Domain::Test {
            value: Operand::This(name),
            ..
        } => vec![name.clone()],
        _ => Vec::new(),
    }
}

fn last_step<'r>(reg: &'r Registry, model: ModelNo, path: &str) -> Res<&'r FieldDef> {
    let steps = reg.walk(model, path)?;
    let last = steps.last().copied();
    reg.def(last.ok_or_else(|| Error::Bug("경로가 비어 있습니다.".to_string()))?)
}

fn check_operand(reg: &Registry, place: Place, def: &FieldDef, op: Op, value: &Operand) -> Res<()> {
    let bad = || {
        Error::Bug(format!(
            "{}에 맞지 않는 조건입니다: {op:?} {value:?}",
            reg.full_name(def)
        ))
    };
    let is_link = def.kind.is_relation() || def.kind == Kind::Id;
    let suits = match op {
        Op::In => true,
        Op::Less | Op::LessOrEqual | Op::Greater | Op::GreaterOrEqual => {
            def.kind.is_number() || matches!(def.kind, Kind::Date | Kind::DateTime)
        }
        Op::Contains | Op::StartsWith => {
            def.kind.is_text() || matches!(def.kind, Kind::One { .. } | Kind::Links { .. })
        }
        Op::Under | Op::Above => {
            let tree = if def.kind == Kind::Id {
                Some(def.model)
            } else {
                def.target
            };
            is_link
                && tree.is_some_and(|tree| reg.model_def(tree).is_ok_and(|m| m.parent.is_some()))
        }
    };
    if !suits {
        return Err(bad());
    }
    let is_text_op = matches!(op, Op::Contains | Op::StartsWith);
    let fits = |value: &Value| match value {
        Value::Null => true,
        Value::Text(_) if is_text_op => true,
        Value::Int(_) if is_link => true,
        value => def.kind.accept(value.clone()).is_ok(),
    };
    let operand_fits = match value {
        Operand::Value(value) => fits(value),
        Operand::OneOf(values) => values.iter().all(fits),
        Operand::Me | Operand::MyCompany | Operand::MyCompanies => is_link,
        Operand::Today => def.kind == Kind::Date,
        Operand::Now => def.kind == Kind::DateTime,
        Operand::This(name) => {
            let this = place.this.ok_or_else(bad)?;
            reg.walk(this, name)?;
            true
        }
    };
    if operand_fits { Ok(()) } else { Err(bad()) }
}

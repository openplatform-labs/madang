//! Follows a path such as `partner_id.country_id.name` through the declarations.

use mbase::{Error, Res};
use mkernel::{FieldDef, Kind, Registry};

/// The field at the end of a path, and the model that has it.
#[derive(Debug, Clone, Copy)]
pub struct Spot<'r> {
    pub model: &'r str,
    pub field: &'r FieldDef,
    /// The path goes through an x2many, so it leads to several values.
    pub is_many: bool,
}

pub fn spot<'r>(registry: &'r Registry, model: &str, path: &str) -> Res<Spot<'r>> {
    let mut owner = registry.model(model)?;
    let mut is_many = false;
    let mut names = path.split('.').peekable();
    loop {
        let name = names.next().unwrap_or("");
        let field = registry.field(&owner.name, name)?;
        if names.peek().is_none() {
            return Ok(Spot {
                model: owner.name.as_str(),
                field,
                is_many,
            });
        }
        is_many |= field.kind.is_x2many();
        owner = registry.model(target(field)?)?;
    }
}

/// The model that a relation points to.
pub fn target(field: &FieldDef) -> Res<&str> {
    match &field.kind {
        Kind::One { to } | Kind::Many { to, .. } | Kind::Links { to } => Ok(to.as_str()),
        _ => Err(Error::Bug(format!("{}은(는) 관계가 아닙니다.", field.name))),
    }
}

/// Splits `date:month` into the path and the period.
pub fn split_period(text: &str) -> (&str, Option<&str>) {
    match text.split_once(':') {
        Some((path, period)) => (path, Some(period)),
        None => (text, None),
    }
}

/// The options of a choice field, as `(key, label)`.
pub fn options(field: &FieldDef) -> &[(String, String)] {
    match &field.kind {
        Kind::Choice(options) => options.as_slice(),
        _ => &[],
    }
}

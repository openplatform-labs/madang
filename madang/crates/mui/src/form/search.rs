//! What a picker offers while somebody types.

use super::draft::filled;
use super::kept::Kept;
use super::sheet::Sheet;
use crate::a2ui::RecordHit;
use crate::ask::Ask;
use crate::format;
use crate::report;
use crate::source::Source;
use crate::spot::target;
use crate::views::{Param, ParamKind};
use mbase::{Error, Res};
use mkernel::{Access, Domain, FieldDef, Operand, Tx, Vals};

/// For a field, `Tx::pick` with the values of the form in `ask.main`, so that `limit_to` with `this` works. For a param,
/// `Tx::suggest` with its limit. The source comes from the browser, so it has to be on a view that the user may see.
pub fn records(
    ask: &Ask,
    tx: &mut Tx,
    source: &Source,
    row: &str,
    query: &str,
    limit: usize,
) -> Res<Vec<RecordHit>> {
    let (model, mut found) = match source {
        Source::Field {
            model,
            field,
            column,
        } => {
            let view = ask.views.forms.get(model).ok_or_else(unknown)?;
            let sheet = Sheet::new(tx, view)?;
            match column {
                None => {
                    let entry = sheet.entry(field).ok_or_else(unknown)?;
                    if !entry.at.field.kind.is_relation() {
                        return Err(unknown());
                    }
                    let form = form_values(ask, tx, model, entry.at.field, None)?;
                    let found = tx.pick(model, field, &form, query, limit)?;
                    (target(entry.at.field)?.to_string(), found)
                }
                Some(column) => {
                    let table = sheet.table(field).ok_or_else(unknown)?;
                    let column = table.column(column).filter(|column| column.is_input);
                    let known = column.ok_or_else(unknown)?.at.field;
                    if !known.kind.is_relation() {
                        return Err(unknown());
                    }
                    let form = form_values(ask, tx, model, known, Some((field, row)))?;
                    let found = tx.pick(table.model, &known.name, &form, query, limit)?;
                    (target(known)?.to_string(), found)
                }
            }
        }
        Source::Dialog { name, param } => {
            let view = ask.views.dialogs.get(name).ok_or_else(unknown)?;
            if !tx.may(&view.model, Access::Read)? {
                return Err(unknown());
            }
            suggested(tx, &view.params, param, query, limit)?
        }
        Source::Report { key, param } => {
            let view = ask.views.report(key).map_err(|_| unknown())?;
            if !report::may_see(tx, view)? {
                return Err(unknown());
            }
            suggested(tx, &view.params, param, query, limit)?
        }
    };
    // Who types a whole name and presses Enter means that one, not the longer one before it.
    let name = query.trim();
    found.sort_by_key(|(_, label)| label != name);
    let mut hits = Vec::new();
    for (id, label) in found {
        let detail = match ask.views.details.get(&model) {
            Some(path) => format::text(tx, &model, id, path)?,
            None => String::new(),
        };
        hits.push(RecordHit {
            id: id.to_string(),
            label,
            detail,
        });
    }
    Ok(hits)
}

/// `param` is the name of a param, or `table/column`. Returns the model of the records too.
fn suggested(
    tx: &mut Tx,
    params: &[Param],
    param: &str,
    query: &str,
    limit: usize,
) -> Res<(String, Vec<(i64, String)>)> {
    let (name, column) = match param.split_once('/') {
        Some((name, column)) => (name, Some(column)),
        None => (param, None),
    };
    let find = |params: &[Param], name: &str| {
        let found = params.iter().find(|param| param.name == name);
        found.map(|param| param.kind.clone())
    };
    let kind = match (find(params, name), column) {
        (Some(ParamKind::Table(columns)), Some(column)) => find(&columns, column),
        (kind, None) => kind,
        _ => None,
    };
    match kind {
        Some(
            ParamKind::Record {
                model,
                limit: domain,
            }
            | ParamKind::Records {
                model,
                limit: domain,
            },
        ) if tx.may(&model, Access::Read)? => {
            let found = tx.suggest(&model, query, domain, limit)?;
            Ok((model, found))
        }
        _ => Err(unknown()),
    }
}

/// The values on the form, or on one of its lines, that the limit of a relation compares with.
fn form_values(
    ask: &Ask,
    tx: &mut Tx,
    model: &str,
    field: &FieldDef,
    line: Option<(&str, &str)>,
) -> Res<Vals> {
    let mut form = Vals::new();
    let wanted = paths_of_this(field);
    if wanted.is_empty() || ask.main.is_null() {
        return Ok(form);
    }
    let kept = Kept::read(tx, ask.main)?;
    if kept.model != model {
        return Err(unknown());
    }
    let view = ask.views.form(model)?;
    let paths: Vec<String> = wanted
        .iter()
        .map(|path| match line {
            Some((table, _)) => format!("{table}.{path}"),
            None => path.clone(),
        })
        .collect();
    let filled = filled(ask, tx, view, kept, &paths)?;
    let values = match line {
        None => Some(&filled.values),
        Some((table, row)) => {
            let state = filled.kept.known_table(table);
            let number = state.and_then(|state| state.number(row));
            let mut lines = filled.lines.get(table).into_iter().flatten();
            lines
                .find(|line| Some(line.id) == number)
                .map(|line| &line.values)
        }
    };
    for path in wanted {
        if let Some(value) = values.and_then(|values| values.get(&path)) {
            form.put(&path, value.clone());
        }
    }
    Ok(form)
}

/// What the limit of a relation compares with, as in `this("partner_id.country_id")`.
pub fn paths_of_this(field: &FieldDef) -> Vec<String> {
    let mut found = Vec::new();
    if let Some(limit) = &field.limit {
        collect(limit, &mut found);
    }
    found.sort();
    found.dedup();
    found
}

fn collect(condition: &Domain, found: &mut Vec<String>) {
    match condition {
        Domain::All | Domain::Nothing | Domain::Allowed { .. } => {}
        Domain::Not(inner) | Domain::Trusted(inner) | Domain::Exists { inside: inner, .. } => {
            collect(inner, found);
        }
        Domain::And(parts) | Domain::Or(parts) => {
            for part in parts {
                collect(part, found);
            }
        }
        Domain::Test { value, .. } => {
            if let Operand::This(path) = value {
                found.push(path.clone());
            }
        }
    }
}

fn unknown() -> Error {
    Error::Access("여기에서는 찾을 수 없습니다.".to_string())
}

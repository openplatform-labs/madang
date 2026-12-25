//! What is in the cells of a table and on the cards of a board. Whole columns are read at once, and only those that are
//! shown.

use crate::a2ui::{BadgeValue, Cell, CellKind};
use crate::format;
use crate::spot::{Spot, spot};
use crate::views::Views;
use mbase::{Dec, Error, Res};
use mkernel::{Domain, Kind, Query, Tx, Value, field};

/// More don't fit into a cell.
const MAX_NAMES: usize = 6;

/// A path that the user may see, and how to show it.
#[derive(Debug, Clone, Copy)]
pub struct Wanted<'a> {
    pub path: &'a str,
    /// The records whose date is shown as the time that is left.
    pub due: Option<&'a Domain>,
    pub hides_zero: bool,
}

impl Wanted<'_> {
    pub fn plain(path: &str) -> Wanted<'_> {
        Wanted {
            path,
            due: None,
            hides_zero: false,
        }
    }
}

/// One row for each record with one cell for each path. What lies behind a record that the user may not read is blank.
pub fn cells(
    views: &Views,
    tx: &mut Tx,
    model: &str,
    ids: &[i64],
    wanted: &[Wanted<'_>],
) -> Res<Vec<Vec<Cell>>> {
    let mut rows: Vec<Vec<Cell>> = ids.iter().map(|_| Vec::new()).collect();
    for one in wanted {
        for (row, cell) in rows.iter_mut().zip(column(views, tx, model, ids, *one)?) {
            row.push(cell);
        }
    }
    Ok(rows)
}

fn column(
    views: &Views,
    tx: &mut Tx,
    model: &str,
    ids: &[i64],
    wanted: Wanted<'_>,
) -> Res<Vec<Cell>> {
    let at = spot(tx.registry(), model, wanted.path)?;
    let values = one_path(tx, model, ids, wanted.path)?;
    let owners = owners(tx, model, ids, wanted.path)?;
    let currencies = currencies(tx, model, ids, wanted.path)?;
    let waiting = match wanted.due {
        Some(condition) => fitting(tx, model, ids, condition)?,
        None => Vec::new(),
    };
    let mut cells = Vec::new();
    for (place, value) in values.into_iter().enumerate() {
        let is_due = ids.get(place).is_some_and(|id| waiting.contains(id));
        let has_owner = owners.get(place).copied().unwrap_or(true);
        let currency = currencies.get(place).copied().flatten();
        cells.push(match value {
            _ if !has_owner => blank(views, at),
            value if wanted.hides_zero && is_zero(&value) => blank(views, at),
            value if is_due => due(tx, &value),
            value => cell(views, tx, at, value, currency)?,
        });
    }
    Ok(cells)
}

/// Who may not see what the condition asks for sees plain dates.
fn fitting(tx: &mut Tx, model: &str, ids: &[i64], condition: &Domain) -> Res<Vec<i64>> {
    if *condition == Domain::All {
        return Ok(ids.to_vec());
    }
    let these = field("id").is_in(ids).and(condition.clone());
    match tx.page(model, &Query::new(these).archived()) {
        Err(Error::Access(_)) => Ok(Vec::new()),
        found => found,
    }
}

fn is_zero(value: &Value) -> bool {
    matches!(value, Value::Int(0)) || matches!(value, Value::Dec(value) if *value == Dec::ZERO)
}

fn one_path(tx: &mut Tx, model: &str, ids: &[i64], path: &str) -> Res<Vec<Value>> {
    let rows = tx.read(model, ids, &[path])?;
    Ok(rows
        .into_iter()
        .map(|row| row.into_iter().next().unwrap_or_default())
        .collect())
}

/// For a path through other records, whether each of them is there and the user may read it. Without one there is no
/// number, not 0. Empty for a field of the record itself.
fn owners(tx: &mut Tx, model: &str, ids: &[i64], path: &str) -> Res<Vec<bool>> {
    let Some((way, _)) = path.rsplit_once('.') else {
        return Ok(Vec::new());
    };
    let owners = one_path(tx, model, ids, &format!("{way}.id"))?;
    Ok(owners
        .iter()
        .map(|owner| matches!(owner, Value::Int(id) if *id > 0))
        .collect())
}

/// Who sees an amount also sees what it is counted in, so nobody has to be asked. Empty for other fields.
fn currencies(tx: &mut Tx, model: &str, ids: &[i64], path: &str) -> Res<Vec<Option<i64>>> {
    let Some(currency) = tx.registry().currency_path(model, path)? else {
        return Ok(Vec::new());
    };
    let found = tx.sudo(|tx| one_path(tx, model, ids, &currency))?;
    Ok(found.iter().map(|value| value.as_ref_id()).collect())
}

fn blank(views: &Views, at: Spot<'_>) -> Cell {
    match format::cell_kind(views, at) {
        CellKind::Check => Cell::Check(false),
        CellKind::Badge => Cell::Badges(Vec::new()),
        _ => Cell::Text(String::new()),
    }
}

fn due(tx: &Tx, value: &Value) -> Cell {
    let day = match value {
        Value::Date(day) => Some(*day),
        Value::DateTime(time) => Some(time.date_in(tx.zone())),
        _ => None,
    };
    let left = day.map(|day| format::due(day, tx.today()));
    Cell::Badges(left.into_iter().collect())
}

fn cell(
    views: &Views,
    tx: &mut Tx,
    at: Spot<'_>,
    value: Value,
    currency: Option<i64>,
) -> Res<Cell> {
    Ok(match (&at.field.kind, value) {
        (Kind::Bool, value) => Cell::Check(value == Value::Bool(true)),
        (Kind::Choice(_), Value::Text(option)) if !option.is_empty() && views.is_state(at) => {
            let tone = views.tone(at.model, &at.field.name, &option);
            let text = format::plain(tx, at.field, &Value::Text(option));
            Cell::Badges(vec![BadgeValue { text, tone }])
        }
        (Kind::Links { to } | Kind::Many { to, .. }, Value::Refs(ids)) => {
            Cell::Text(names(tx, to, &ids)?)
        }
        (Kind::One { to }, Value::Ref(id)) => Cell::Text(tx.name_of(to, id)?),
        (Kind::Money { .. }, Value::Dec(value)) => {
            Cell::Text(format::amount_of(tx, at, value, currency)?)
        }
        (_, value) if value.is_empty() => blank(views, at),
        (_, value) => Cell::Text(format::plain(tx, at.field, &value)),
    })
}

fn names(tx: &mut Tx, model: &str, ids: &[i64]) -> Res<String> {
    let mut names = Vec::new();
    for id in ids.iter().take(MAX_NAMES) {
        names.push(tx.name_of(model, *id)?);
    }
    let others = ids.len().saturating_sub(MAX_NAMES);
    let names = names.join(", ");
    Ok(match others {
        0 => names,
        _ => format!("{names} 외 {others}건"),
    })
}

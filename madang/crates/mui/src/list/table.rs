//! The rows of a list.

use crate::a2ui::{CellKind, Named, TableColumn, TableGroup, TableRow, Tone};
use crate::ask::Ask;
use crate::extras;
use crate::format;
use crate::list::cells::{Wanted, cells};
use crate::list::key::key_of;
use crate::list::{paging, sums};
use crate::place::ListQuery;
use crate::shell::is_only_company;
use crate::spot::{Spot, split_period, spot};
use crate::views::{Column, ListView, Views};
use mbase::{Error, Res};
use mkernel::{Domain, Query, Tx, field};
use std::collections::BTreeMap;

/// More can't be read, and each has to be drawn.
const MAX_GROUPS: usize = 200;
/// An open group shows its first rows. The list with a condition has all of them, page by page.
const MAX_ROWS: usize = 100;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Groups {
    pub groups: Vec<TableGroup>,
    pub total: usize,
    /// There are more than fit on the screen.
    pub is_cut: bool,
}

/// The columns that the user may see, and behind them what the company has added.
pub fn columns(views: &Views, tx: &mut Tx, view: &ListView) -> Res<Vec<TableColumn>> {
    let mut columns = Vec::new();
    for column in visible(tx, view)? {
        let at = spot(tx.registry(), &view.model, &column.path)?;
        let label = if column.label.is_empty() {
            at.field.label.as_str()
        } else {
            column.label.as_str()
        };
        columns.push(TableColumn {
            field: column.path.clone(),
            label: label.to_string(),
            kind: if column.due.is_some() {
                CellKind::Badge
            } else {
                format::cell_kind(views, at)
            },
            sortable: is_sortable(tx, view, at, &column.path),
            hide_narrow: column.hides_narrow,
            unit_of: column.unit_of.clone(),
        });
    }
    for extra in extras::in_lists(tx, &view.model)? {
        columns.push(TableColumn {
            field: extras::key(&extra),
            kind: extras::cell_kind(&extra),
            label: extra.name,
            sortable: false,
            hide_narrow: true,
            unit_of: String::new(),
        });
    }
    Ok(columns)
}

fn visible<'v>(tx: &mut Tx, view: &'v ListView) -> Res<Vec<&'v Column>> {
    let mut columns: Vec<&Column> = Vec::new();
    for column in &view.columns {
        let at = spot(tx.registry(), &view.model, &column.path)?;
        // What comes first is the name of the row.
        let is_known = !columns.is_empty() && is_only_company(tx, at.field)?;
        if tx.may_see(&view.model, &column.path)? && !is_known {
            columns.push(column);
        }
    }
    Ok(columns)
}

/// A value that is computed on demand would have to be computed for every match first.
fn is_sortable(tx: &Tx, view: &ListView, at: Spot<'_>, path: &str) -> bool {
    let is_stored = at.field.stored || !at.field.is_computed();
    is_stored && !at.is_many && tx.registry().check_order(&view.model, path).is_ok()
}

/// Whether the user may sort by this column.
pub fn may_sort(tx: &mut Tx, view: &ListView, path: &str) -> Res<bool> {
    let columns = visible(tx, view)?;
    if !columns.iter().any(|column| column.path == path) {
        return Ok(false);
    }
    let at = spot(tx.registry(), &view.model, path)?;
    Ok(is_sortable(tx, view, at, path))
}

/// These records as rows, with the marks of the list.
pub fn rows(ask: &Ask, tx: &mut Tx, view: &ListView, ids: &[i64]) -> Res<Vec<TableRow>> {
    let columns = visible(tx, view)?;
    let wanted: Vec<Wanted> = columns
        .iter()
        .map(|column| Wanted {
            path: column.path.as_str(),
            due: column.due.as_ref(),
            hides_zero: column.hides_zero,
        })
        .collect();
    let cells = cells(ask.views, tx, &view.model, ids, &wanted)?;
    let marks = marks(tx, view, ids)?;
    let added = extras::in_lists(tx, &view.model)?;
    let more = extras::cells(tx, &view.model, &added, ids)?;
    let mut rows = Vec::new();
    for ((id, cells), more) in ids.iter().zip(cells).zip(more) {
        let fields = columns.iter().map(|column| column.path.clone());
        let fields = fields.chain(added.iter().map(extras::key));
        rows.push(TableRow {
            id: id.to_string(),
            cells: Named(fields.zip(cells.into_iter().chain(more)).collect()),
            tone: marks.get(id).copied(),
        });
    }
    Ok(rows)
}

/// The first condition that fits a row decides.
pub fn marks(tx: &mut Tx, view: &ListView, ids: &[i64]) -> Res<BTreeMap<i64, Tone>> {
    let mut marks = BTreeMap::new();
    for (tone, condition) in &view.marks {
        let these = field("id").is_in(ids).and(condition.clone());
        match tx.page(&view.model, &Query::new(these).archived()) {
            Ok(found) => {
                for id in found {
                    marks.entry(id).or_insert(*tone);
                }
            }
            // The color would tell what the user may not see.
            Err(Error::Access(_)) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(marks)
}

/// The matches in groups. Only those in `query.open` have rows.
pub fn groups(
    ask: &Ask,
    tx: &mut Tx,
    view: &ListView,
    query: &ListQuery,
    matches: &Domain,
) -> Res<Groups> {
    let paths = summed(tx, view)?;
    let mut found = match extras::grouped(tx, &view.model, &query.group)? {
        Some(extra) => sums::bunches_of_extra(tx, &view.model, matches, &extra, &paths)?,
        None => sums::bunches(tx, &view.model, matches, Some(&query.group), &paths)?,
    };
    let order = paging::order(tx, view, &query.sort)?;
    let (by, _) = split_period(&query.group);
    if paging::path_of(&order) == by && paging::is_descending(&order) {
        found.reverse();
    }
    let mut out = Groups {
        total: found.iter().map(|bunch| bunch.count).sum(),
        is_cut: found.len() > MAX_GROUPS,
        groups: Vec::new(),
    };
    for bunch in found.into_iter().take(MAX_GROUPS) {
        let key = key_of(&bunch.key);
        let mut group = TableGroup {
            label: bunch.label,
            count: bunch.count,
            totals: bunch.totals,
            rows: Vec::new(),
            key,
        };
        if query.open.contains(&group.key) {
            let first = Query::new(bunch.domain).order(&order).page(0, MAX_ROWS);
            let ids = tx.page(&view.model, &first)?;
            group.rows = rows(ask, tx, view, &ids)?;
            if bunch.count > MAX_ROWS {
                group.label = format!("{} (처음 {MAX_ROWS}건)", group.label);
            }
        }
        out.groups.push(group);
    }
    Ok(out)
}

/// The sums of all matches, by column. One for each currency.
pub fn totals(tx: &mut Tx, view: &ListView, matches: &Domain) -> Res<Named<String>> {
    let paths = summed(tx, view)?;
    sums::totals(tx, &view.model, matches, &paths)
}

fn summed<'v>(tx: &mut Tx, view: &'v ListView) -> Res<Vec<&'v str>> {
    let mut paths = visible(tx, view)?;
    paths.retain(|column| column.is_summed);
    Ok(paths.iter().map(|column| column.path.as_str()).collect())
}

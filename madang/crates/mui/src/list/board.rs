//! A list as cards in columns.

pub mod cards;
mod extra;
mod moving;
mod rights;

pub use moving::move_card;
pub use rights::can_move;

use crate::a2ui::{BoardColumn, Mode};
use crate::ask::Ask;
use crate::extras;
use crate::list::chosen::Chosen;
use crate::list::key::{EMPTY, key_of};
use crate::list::paging;
use crate::list::sums::{Bunch, bunches};
use crate::place::{ListPlace, ListQuery, Place};
use crate::spot::{options, spot};
use crate::views::{BoardView, Condition, ListView};
use mbase::Res;
use mkernel::{Access, Domain, Kind, Query, Tx, Value};

const MAX_COLUMNS: usize = 40;
/// A column with more has a link to the rest.
const MAX_CARDS: usize = 50;
/// So many of all matches are looked at for the first cards of all columns.
const PORTION: usize = 1_000;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shown {
    pub columns: Vec<BoardColumn>,
    /// What the user has to know about it.
    pub note: Option<String>,
}

/// A column before its cards are read.
struct Lane {
    key: Value,
    label: String,
    is_folded: bool,
}

/// What a column needs to find its cards.
struct Wanted {
    key: Value,
    count: usize,
    matches: Domain,
}

/// Every option of the field is a column, also an empty one.
pub fn shown(ask: &Ask, tx: &mut Tx, list: &Chosen, board: &BoardView) -> Res<Shown> {
    let view = list.view;
    if let Some(extra) = extras::grouped(tx, &view.model, &list.query.group)? {
        return extra::shown(ask, tx, list, board, &extra);
    }
    let has_amount = !board.amount.is_empty() && tx.may_see(&view.model, &board.amount)?;
    let sums = [board.amount.as_str()];
    let sums = if has_amount { &sums[..] } else { &[] };
    let by = Some(board.by.as_str());
    let mut bunches = bunches(tx, &view.model, &list.matches, by, sums)?;
    let mut lanes = lanes(tx, view, board, &bunches)?;
    let is_cut = lanes.len() > MAX_COLUMNS;
    lanes.truncate(MAX_COLUMNS);
    unfold_if_alone(&mut lanes, &bunches);

    let mut columns = Vec::new();
    let mut wanted = Vec::new();
    for lane in lanes {
        let place = bunches.iter().position(|bunch| bunch.key == lane.key);
        let bunch = place.map(|place| bunches.swap_remove(place));
        let count = bunch.as_ref().map_or(0, |bunch| bunch.count);
        let matches = bunch.as_ref().map(|bunch| bunch.domain.clone());
        columns.push(BoardColumn {
            id: key_of(&lane.key),
            label: lane.label,
            count,
            cards: Vec::new(),
            total: total(bunch),
            locked: !rights::takes_cards(tx, view, board, &lane.key)?,
            folded: lane.is_folded,
            location: if count > MAX_CARDS {
                whole_column(list, board, &lane.key)
            } else {
                String::new()
            },
        });
        wanted.push(Wanted {
            key: lane.key,
            count: count.min(MAX_CARDS),
            matches: matches.unwrap_or(Domain::Nothing),
        });
    }
    let ids = first_cards(tx, list, board, &wanted)?;
    let all = ids.concat();
    let mut cards = cards::cards(ask, tx, view, board.into(), &all)?;
    for (card, id) in cards.iter_mut().zip(&all) {
        card.locked = !rights::may_leave(ask, tx, view, board, *id)?;
    }
    let mut cards = cards.into_iter();
    for (column, ids) in columns.iter_mut().zip(&ids) {
        column.cards = cards.by_ref().take(ids.len()).collect();
    }
    Ok(Shown {
        columns,
        note: is_cut.then(|| format!("칸이 많아 처음 {MAX_COLUMNS}개만 보입니다.")),
    })
}

/// If all cards are in folded columns, they are what the user has asked for.
fn unfold_if_alone(lanes: &mut [Lane], bunches: &[Bunch]) {
    let is_open = |lane: &Lane| {
        !lane.is_folded
            && bunches
                .iter()
                .any(|bunch| bunch.key == lane.key && bunch.count > 0)
    };
    if lanes.iter().any(is_open) {
        return;
    }
    for lane in lanes {
        lane.is_folded = lane.is_folded && !bunches.iter().any(|bunch| bunch.key == lane.key);
    }
}

/// The first cards of each column, as many as wanted. Most columns get theirs from the first of all matches, and the
/// others are looked at on their own.
fn first_cards(
    tx: &mut Tx,
    list: &Chosen,
    board: &BoardView,
    wanted: &[Wanted],
) -> Res<Vec<Vec<i64>>> {
    let model = list.view.model.as_str();
    let order = order(tx, list, board)?;
    let first = Query::new(list.matches.clone())
        .order(&order)
        .page(0, PORTION);
    let ids = tx.page(model, &first)?;
    let values = tx.read(model, &ids, &[&board.by])?;
    let mut found: Vec<Vec<i64>> = wanted.iter().map(|_| Vec::new()).collect();
    for (id, value) in ids.iter().zip(values.into_iter().flatten()) {
        let mut columns = wanted.iter().zip(found.iter_mut());
        if let Some((column, ids)) = columns.find(|(column, _)| column.key == value)
            && ids.len() < column.count
        {
            ids.push(*id);
        }
    }
    for (column, ids) in wanted.iter().zip(&mut found) {
        if ids.len() < column.count {
            let own = Query::new(column.matches.clone()).order(&order);
            *ids = tx.page(model, &own.page(0, column.count))?;
        }
    }
    Ok(found)
}

fn total(bunch: Option<Bunch>) -> String {
    let totals = bunch.map(|bunch| bunch.totals.0).unwrap_or_default();
    let first = totals.into_iter().next();
    first.map(|(_, text)| text).unwrap_or_default()
}

/// The order of the cards in a column: the one that users make by moving them, or else that of the table.
pub fn order(tx: &mut Tx, list: &Chosen, board: &BoardView) -> Res<String> {
    let first = if board.sequence.is_empty() {
        &list.query.sort
    } else {
        &board.sequence
    };
    paging::order(tx, list.view, first)
}

/// The options of the field in their order, and then what else the cards have: a record that is archived by now or that
/// the user may not read. Cards without a value stand first.
fn lanes(tx: &mut Tx, view: &ListView, board: &BoardView, bunches: &[Bunch]) -> Res<Vec<Lane>> {
    let at = spot(tx.registry(), &view.model, &board.by)?;
    let mut lanes = Vec::new();
    match &at.field.kind {
        Kind::Choice(_) => {
            for (option, label) in options(at.field) {
                lanes.push(Lane {
                    key: Value::Text(option.clone()),
                    label: label.clone(),
                    is_folded: board.folded.contains(option),
                });
            }
        }
        Kind::One { to } => lanes = record_lanes(tx, board, to)?,
        _ => {}
    }
    for bunch in bunches {
        if bunch.key.is_empty() {
            let without = Lane {
                key: bunch.key.clone(),
                label: EMPTY.to_string(),
                is_folded: false,
            };
            lanes.insert(0, without);
        } else if !lanes.iter().any(|lane| lane.key == bunch.key) {
            lanes.push(Lane {
                key: bunch.key.clone(),
                label: bunch.label.clone(),
                is_folded: false,
            });
        }
    }
    Ok(lanes)
}

/// None if there are too many: then only those with cards are of interest.
fn record_lanes(tx: &mut Tx, board: &BoardView, model: &str) -> Res<Vec<Lane>> {
    if !tx.may(model, Access::Read)? {
        return Ok(Vec::new());
    }
    let few = Query::new(Domain::All).page(0, MAX_COLUMNS.saturating_add(1));
    let ids = tx.page(model, &few)?;
    if ids.len() > MAX_COLUMNS {
        return Ok(Vec::new());
    }
    let mut folded = Vec::new();
    if !board.fold_field.is_empty() && tx.may_see(model, &board.fold_field)? {
        folded = tx.read(model, &ids, &[&board.fold_field])?;
    }
    let mut folded = folded.into_iter().flatten();
    let mut lanes = Vec::new();
    for id in ids {
        lanes.push(Lane {
            key: Value::Ref(id),
            label: tx.name_of(model, id)?,
            is_folded: folded.next() == Some(Value::Bool(true)),
        });
    }
    Ok(lanes)
}

/// The address of the table with all cards of a column. Empty if the list has no way to say it.
fn whole_column(list: &Chosen, board: &BoardView, key: &Value) -> String {
    let view = list.view;
    let mut query = ListQuery {
        mode: (view.mode != Mode::Table).then_some(Mode::Table),
        offset: 0,
        ..list.query.clone()
    };
    let has_facet = view
        .facets
        .iter()
        .any(|facet| matches!(&facet.condition, Condition::Each(field) if *field == board.by));
    if has_facet && !key.is_empty() {
        let prefix = format!("{}:", board.by);
        let mut chosen = list.facets.clone();
        chosen.retain(|id| !id.starts_with(&prefix));
        chosen.push(format!("{prefix}{}", key_of(key)));
        query.facets = Some(chosen);
        query.group = String::new();
    } else if view.group_by.contains(&board.by) {
        query.group = board.by.clone();
    } else {
        return String::new();
    }
    let place = Place::List(ListPlace {
        key: view.key.clone(),
        query,
    });
    place.location()
}

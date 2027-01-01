//! Lists: a table, a board, a chart, a schedule or a calendar of the records of one model.
//!
//! The functions here are called from `dispatch` and `screen`; `ask.here` is the list with what the user has chosen on
//! it, which `chosen` checks. `show` builds the surface, `query` only sends new data, so the search field keeps its
//! focus.

pub mod board;
mod bulk;
mod calendar;
mod cells;
mod chart;
pub mod chosen;
pub mod days;
pub mod facets;
mod gantt;
pub mod key;
mod page;
pub mod paging;
mod period;
mod sums;
mod table;

use crate::a2ui::Mode;
use crate::ask::Ask;
use crate::desk::KeptList;
use crate::place::{FormPlace, ListPlace, ListQuery, Place, record_id};
use crate::reply::Reply;
use crate::screen;
use crate::spot::{spot, target};
use crate::views::ListView;
use mbase::{Error, Res};
use mkernel::{Access, Domain, Tx};

/// Whether the user sees this list at all: on the rail, in the command line and by its address.
pub fn may_see(tx: &mut Tx, view: &ListView) -> Res<bool> {
    Ok(in_one_of(tx, &view.groups)? && tx.may(&view.model, Access::Read)?)
}

/// Whether the user is in one of the groups. No group means everybody.
pub fn in_one_of(tx: &mut Tx, groups: &[String]) -> Res<bool> {
    for group in groups {
        if tx.has_group(group)? {
            return Ok(true);
        }
    }
    Ok(groups.is_empty())
}

pub fn show(ask: &Ask, tx: &mut Tx, reply: &mut Reply, place: &ListPlace) -> Res<()> {
    let list = chosen::chosen(ask, tx, place)?;
    page::show(ask, tx, reply, list)
}

/// Sends the rows, groups, board or chart for `ask.here` to the list that is on the screen, and takes the selection
/// away.
pub fn query(ask: &Ask, tx: &mut Tx, reply: &mut Reply) -> Res<()> {
    let list = chosen::here(ask, tx)?;
    page::update(ask, tx, reply, list)
}

/// Shows the same matches in another way.
pub fn view(ask: &Ask, tx: &mut Tx, reply: &mut Reply, mode: Mode) -> Res<()> {
    let list = chosen::here(ask, tx)?;
    let place = ListPlace {
        key: list.view.key.clone(),
        query: ListQuery {
            mode: Some(mode),
            offset: 0,
            ..list.query
        },
    };
    show(ask, tx, reply, &place)
}

/// Opens the form of a row, or of what the row belongs to, with the key of this list in its place.
pub fn open_row(ask: &Ask, tx: &mut Tx, reply: &mut Reply, row: &str) -> Res<()> {
    let list = chosen::here(ask, tx)?;
    let id = record_id(row)?;
    screen::must_see(tx, &list.view.model, id)?;
    let (model, id) = opened(tx, list.view, id)?;
    let form = FormPlace {
        model,
        id: Some(id),
        list: list.view.key.clone(),
    };
    screen::show(ask, tx, reply, &Place::Form(form))
}

/// See `ListView::opens`. The record of the row itself if the user can't see the other one.
fn opened(tx: &mut Tx, view: &ListView, id: i64) -> Res<(String, i64)> {
    if !view.opens.is_empty() && tx.may_see(&view.model, &view.opens)? {
        let to = target(spot(tx.registry(), &view.model, &view.opens)?.field)?.to_string();
        if let Some(other) = tx.link(&view.model, id, &view.opens)?
            && tx.may_record(&to, other, Access::Read)?
        {
            return Ok((to, other));
        }
    }
    Ok((view.model.clone(), id))
}

/// Shows the records behind a part of a chart as a table. What the user has chosen stays, and the part comes on top.
pub fn pick(ask: &Ask, tx: &mut Tx, reply: &mut Reply, category: &str, series: &str) -> Res<()> {
    let list = chosen::here(ask, tx)?;
    let view = list.view;
    let Some(chart) = &view.chart else {
        return Err(Error::Invalid("이 목록에는 차트가 없습니다.".to_string()));
    };
    let (before, title, from) = match list.kept {
        Some(kept) => (kept.domain, kept.title, kept.from),
        None => (Domain::All, String::new(), ask.here.clone()),
    };
    let within = view.only.clone().and(before);
    let picked = chart::part(tx, view, chart, &within, category, series)?;
    let title = if title.is_empty() {
        picked.title
    } else {
        format!("{title} · {}", picked.title)
    };
    let kept = ask.desk.keep_list(KeptList {
        model: view.model.clone(),
        domain: picked.domain,
        title,
        from,
    });
    let place = ListPlace {
        key: view.key.clone(),
        query: ListQuery {
            mode: Some(Mode::Table),
            offset: 0,
            kept,
            ..list.query
        },
    };
    show(ask, tx, reply, &place)
}

/// Runs one of `ListView::bulk` on the selected rows, or opens the dialog that its button `asks`. All rows or none.
pub fn run(ask: &Ask, tx: &mut Tx, reply: &mut Reply, action: &str, ids: &[i64]) -> Res<()> {
    let list = chosen::here(ask, tx)?;
    bulk::run(ask, tx, reply, list, action, ids)
}

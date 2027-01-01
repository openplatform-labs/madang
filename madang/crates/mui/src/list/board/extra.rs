//! A board whose columns are the options of something that the company has added. To move a card is to write it, for who
//! may change the document.

use super::cards::cards;
use super::moving::refusal;
use super::{MAX_CARDS, Shown, order, total};
use crate::a2ui::{BoardColumn, Mode};
use crate::act::Move;
use crate::ask::Ask;
use crate::extras;
use crate::list::chosen::Chosen;
use crate::list::days::may_write;
use crate::list::key::key_of;
use crate::list::sums::bunches_of_extra;
use crate::place::{ListPlace, ListQuery, Place};
use crate::screen;
use crate::views::BoardView;
use mbase::{Error, Res};
use mkernel::{Access, Extra, Query, Tx, Value};

pub fn shown(
    ask: &Ask,
    tx: &mut Tx,
    list: &Chosen,
    board: &BoardView,
    extra: &Extra,
) -> Res<Shown> {
    let view = list.view;
    let has_amount = !board.amount.is_empty() && tx.may_see(&view.model, &board.amount)?;
    let sums = [board.amount.as_str()];
    let sums = if has_amount { &sums[..] } else { &[] };
    let mut bunches = bunches_of_extra(tx, &view.model, &list.matches, extra, sums)?;
    let order = order(tx, list, board)?;
    let locked = !tx.may(&view.model, Access::Update)?;
    let mut columns = Vec::new();
    for (key, label, _) in extras::parts(extra) {
        let place = bunches.iter().position(|bunch| bunch.key == key);
        let bunch = place.map(|place| bunches.swap_remove(place));
        let count = bunch.as_ref().map_or(0, |bunch| bunch.count);
        let mut found = Vec::new();
        if let Some(bunch) = &bunch {
            let first = Query::new(bunch.domain.clone()).order(&order);
            let ids = tx.page(&view.model, &first.page(0, MAX_CARDS))?;
            found = cards(ask, tx, view, board.into(), &ids)?;
            for (card, id) in found.iter_mut().zip(ids) {
                card.locked = !may_write(ask, tx, view, id)?;
            }
        }
        columns.push(BoardColumn {
            id: key_of(&key),
            label,
            count,
            cards: found,
            total: total(bunch),
            locked,
            folded: false,
            location: if count > MAX_CARDS {
                whole_column(list, extra, &key)
            } else {
                String::new()
            },
        });
    }
    // Who works in two companies has others on the same list, which can't have it.
    let all = tx.count(&view.model, list.matches.clone())?;
    let here: usize = columns.iter().map(|column| column.count).sum();
    let others = all.saturating_sub(here);
    Ok(Shown {
        columns,
        note: (others > 0).then(|| {
            format!(
                "'{}' 항목이 없는 회사의 {others}건은 빠졌습니다.",
                extra.name
            )
        }),
    })
}

/// The address of the table with all cards of a column.
fn whole_column(list: &Chosen, extra: &Extra, key: &Value) -> String {
    let name = extras::key(extra);
    let prefix = format!("{name}:");
    let mut chosen = list.facets.clone();
    chosen.retain(|id| !id.starts_with(&prefix));
    let id = key_of(key);
    let id = if id.is_empty() { "empty" } else { id.as_str() };
    chosen.push(format!("{prefix}{id}"));
    let place = Place::List(ListPlace {
        key: list.view.key.clone(),
        query: ListQuery {
            mode: (list.view.mode != Mode::Table).then_some(Mode::Table),
            offset: 0,
            facets: Some(chosen),
            group: String::new(),
            ..list.query.clone()
        },
    });
    place.location()
}

pub fn carry_out(ask: &Ask, tx: &mut Tx, list: &Chosen, extra: &Extra, moved: &Move) -> Res<()> {
    let (view, card) = (list.view, moved.card);
    let model = view.model.as_str();
    screen::must_see(tx, model, card)?;
    let now = tx.extra_values(model, extra, &[card])?;
    let now = key_of(&now.into_iter().next().unwrap_or_default());
    if !tx.matches(model, card, &view.only)? || now != moved.from {
        return Err(Error::Conflict(
            "그 사이에 다른 사람이 옮긴 카드입니다. 지금 상태를 다시 보여 드립니다.".to_string(),
        ));
    }
    if moved.from == moved.to {
        return Err(refusal("이 보드에서는 카드의 순서를 바꿀 수 없습니다."));
    }
    if !may_write(ask, tx, view, card)? {
        return Err(refusal("이 카드는 옮길 수 없습니다."));
    }
    let mut parts = extras::parts(extra).into_iter();
    let value = parts.find(|(value, ..)| key_of(value) == moved.to);
    let (value, ..) = value.ok_or_else(|| refusal("없는 칸입니다."))?;
    tx.set_extras(model, card, vec![(extra.id, value)])
}

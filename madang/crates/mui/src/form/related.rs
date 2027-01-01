//! The line below the head of a saved record: how much of each thing belongs to it, and the way to the list.

use crate::a2ui::{At, Id, RelatedItem, RelatedLine, Ui};
use crate::ask::Ask;
use crate::desk::KeptList;
use crate::place::{FormPlace, ListPlace, ListQuery, Place};
use crate::reply::Reply;
use crate::views::{FormView, ListView, Related};
use crate::{act, list, screen};
use mbase::{Error, Res};
use mkernel::{Domain, Tx, field};

/// `None` if there is nothing to say. What the user may not see is left out, and so is what there is none of: the two
/// look the same.
pub fn line(
    ask: &Ask,
    tx: &mut Tx,
    ui: &mut Ui,
    view: &FormView,
    place: &FormPlace,
    id: i64,
) -> Res<Option<Id>> {
    let mut items = Vec::new();
    for one in &view.related {
        let count = count(ask, tx, one, id)?.map_or(0, |(_, count)| count);
        if count > 0 {
            items.push(RelatedItem {
                id: one.id.clone(),
                label: one.label.clone(),
                count,
            });
        }
    }
    if items.is_empty() {
        return Ok(None);
    }
    let items = ui.put(At::new("/related"), items);
    let here = Place::Form(place.clone());
    Ok(Some(ui.add(
        "related",
        RelatedLine::new(items, act::related(&here)),
    )))
}

/// The list behind one of them, with the way back to the record.
pub fn open(ask: &Ask, tx: &mut Tx, reply: &mut Reply, place: &FormPlace, name: &str) -> Res<()> {
    let unknown = || Error::Invalid("없는 목록입니다.".to_string());
    let id = place.id.ok_or_else(unknown)?;
    screen::must_see(tx, &place.model, id)?;
    let view = ask.views.form(&place.model)?;
    let one = view.related.iter().find(|one| one.id == name);
    let one = one.ok_or_else(unknown)?;
    let (list, _) = count(ask, tx, one, id)?.ok_or_else(unknown)?;
    let kept = ask.desk.keep_list(KeptList {
        model: one.model.clone(),
        domain: belonging(one, id),
        title: format!("{} {}", tx.label(&place.model, id)?, one.label),
        from: Place::Form(place.clone()),
    });
    let query = ListQuery {
        facets: Some(Vec::new()),
        kept,
        ..ListQuery::default()
    };
    let key = list.key.clone();
    screen::show(ask, tx, reply, &Place::List(ListPlace { key, query }))
}

/// Not `trusted`: a condition on a field that is hidden from the user is refused, here and in the list.
fn belonging(one: &Related, id: i64) -> Domain {
    field(&one.path).eq(id).and(one.when.clone())
}

/// The list and how many it would show. `None` if the user may not go there, or if the number would tell what is in a
/// field that is hidden from them.
fn count<'v>(
    ask: &Ask<'v>,
    tx: &mut Tx,
    one: &Related,
    id: i64,
) -> Res<Option<(&'v ListView, usize)>> {
    let Some(list) = ask.views.list_for(&one.model, &one.list) else {
        return Ok(None);
    };
    if !list::may_see(tx, list)? {
        return Ok(None);
    }
    match tx.count(&one.model, list.only.clone().and(belonging(one, id))) {
        Ok(count) => Ok(Some((list, count))),
        Err(Error::Access(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

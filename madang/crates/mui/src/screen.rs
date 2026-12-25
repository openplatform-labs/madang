//! From one screen to another.

use crate::a2ui::Tone;
use crate::ask::Ask;
use crate::desk::{KeptList, OpenDialog};
use crate::place::{ListPlace, ListQuery, Place};
use crate::reply::Reply;
use crate::{dialog, form, list, report, shell};
use mbase::{Error, Res};
use mkernel::{Access, Outcome, Tx};

/// Shows another screen in `main`. It fails if the user may not see it, with the same words as if it weren't there.
pub fn show(ask: &Ask, tx: &mut Tx, reply: &mut Reply, place: &Place) -> Res<()> {
    must_visit(ask, tx, place)?;
    match place {
        Place::Home => shell::home::show(ask, tx, reply),
        Place::List(place) => list::show(ask, tx, reply, place),
        Place::Form(place) => form::show(ask, tx, reply, place),
        Place::Report(place) => report::show(ask, tx, reply, place),
    }
}

/// Call it before anything is done with a record whose id came from the browser. The kernel tells apart a record that is
/// gone and one that the user may not see; the user must not learn the difference.
pub fn must_see(tx: &mut Tx, model: &str, id: i64) -> Res<()> {
    if tx.registry().has_model(model) && tx.may_record(model, id, Access::Read)? {
        return Ok(());
    }
    Err(Error::NotFound(
        "찾는 문서가 없습니다. 지워졌거나 볼 권한이 없습니다.".to_string(),
    ))
}

/// Whether the user could open this screen, so that nothing offers a way that ends at a wall.
pub fn may_visit(ask: &Ask, tx: &mut Tx, place: &Place) -> Res<bool> {
    match place {
        Place::Home => Ok(true),
        Place::List(place) => match ask.views.list(&place.key) {
            Ok(view) => list::may_see(tx, view),
            Err(_) => Ok(false),
        },
        Place::Report(place) => match ask.views.report(&place.key) {
            Ok(view) => report::may_see(tx, view),
            Err(_) => Ok(false),
        },
        Place::Form(place) => {
            if !ask.views.forms.contains_key(&place.model) {
                return Ok(false);
            }
            match place.id {
                Some(id) => tx.may_record(&place.model, id, Access::Read),
                None => tx.may(&place.model, Access::Create),
            }
        }
    }
}

pub fn must_visit(ask: &Ask, tx: &mut Tx, place: &Place) -> Res<()> {
    if may_visit(ask, tx, place)? {
        return Ok(());
    }
    Err(Error::NotFound(shell::errors::GONE.to_string()))
}

/// Shows the same screen with the data as it is now.
pub fn refresh(ask: &Ask, tx: &mut Tx, reply: &mut Reply) -> Res<()> {
    match &ask.here {
        Place::Home => shell::home::show(ask, tx, reply),
        Place::List(_) => list::query(ask, tx, reply),
        Place::Form(place) => form::show(ask, tx, reply, place),
        Place::Report(_) => report::query(ask, tx, reply),
    }
}

/// Shows what an action of these records came to.
pub fn after(
    ask: &Ask,
    tx: &mut Tx,
    reply: &mut Reply,
    model: &str,
    ids: &[i64],
    outcome: Outcome,
) -> Res<()> {
    match outcome {
        Outcome::Done => {
            if ask.here == Place::Home {
                reply.notice(Tone::Good, &done(tx, model, ids)?);
            }
            stay(ask, tx, reply)
        }
        Outcome::Notice(text) => {
            reply.notice(Tone::Good, &text);
            stay(ask, tx, reply)
        }
        Outcome::Dialog { name, args } => {
            let open = OpenDialog {
                name,
                model: model.to_string(),
                ids: ids.to_vec(),
                args,
                rows: Vec::new(),
                below: ask.here.clone(),
            };
            dialog::open(ask, tx, reply, open)
        }
        Outcome::Open { .. } | Outcome::OpenList { .. } => {
            let place = destination(ask, &ask.here, outcome)?;
            show(ask, tx, reply, &place)
        }
    }
}

/// On the home screen the record is gone from the list, and nothing else would say that it went well.
fn done(tx: &mut Tx, model: &str, ids: &[i64]) -> Res<String> {
    if let [id] = ids
        && tx.may_record(model, *id, Access::Read)?
    {
        return Ok(format!("'{}' 처리했습니다.", tx.label(model, *id)?));
    }
    Ok("처리했습니다.".to_string())
}

/// The same screen, unless the action has taken it away from the user, such as a document that now belongs to somebody
/// else. Then it is the list that the document was opened from.
fn stay(ask: &Ask, tx: &mut Tx, reply: &mut Reply) -> Res<()> {
    if may_visit(ask, tx, &ask.here)? {
        return refresh(ask, tx, reply);
    }
    if let Place::Form(form) = &ask.here {
        let list = Place::list(&form.list);
        if may_visit(ask, tx, &list)? {
            return show(ask, tx, reply, &list);
        }
    }
    show(ask, tx, reply, &Place::Home)
}

/// The screen that `Outcome::Open` and `Outcome::OpenList` lead to from this one.
pub fn destination(ask: &Ask, from: &Place, outcome: Outcome) -> Res<Place> {
    match outcome {
        Outcome::Open { model, id } => Ok(Place::form(&model, Some(id))),
        Outcome::OpenList {
            model,
            domain,
            title,
        } => {
            let view = ask.views.list_of(&model);
            let view = view.ok_or_else(|| Error::Bug(format!("{model}의 목록이 없습니다.")))?;
            let kept = ask.desk.keep_list(KeptList {
                model,
                domain: domain.trusted(),
                title,
                from: from.clone(),
            });
            Ok(Place::List(ListPlace {
                key: view.key.clone(),
                query: ListQuery {
                    facets: Some(Vec::new()),
                    kept,
                    ..ListQuery::default()
                },
            }))
        }
        Outcome::Done | Outcome::Notice(_) | Outcome::Dialog { .. } => Ok(ask.here.clone()),
    }
}

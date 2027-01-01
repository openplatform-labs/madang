//! One record, to read and to edit.
//!
//! Owner: form side. The functions here are called from `dispatch` and `screen`.
//!
//! The server keeps no open forms. An edit screen sends its data model with every request: the values at
//! `paths::draft`, and at `paths::form_state` what the last answer has put there (`kept::Kept`). So a form survives a
//! new login and two tabs don't disturb each other. The difference between the two is what the user has done (`change`),
//! and the kernel computes the form from it again (`draft`). `editing` draws the whole page from that, and `update` sends
//! what is different from the page on the screen.

mod cells;
mod change;
pub mod condition;
pub mod draft;
mod editing;
mod extras;
mod flow;
mod header;
mod kept;
mod lines;
pub mod log;
mod look;
mod order;
mod reading;
pub mod related;
mod run;
mod save;
pub mod saved;
pub mod search;
mod sheet;
mod update;
mod wire;

use crate::a2ui::Tone;
use crate::act::Change;
use crate::ask::Ask;
use crate::list;
use crate::place::{FormPlace, Place};
use crate::reply::Reply;
use crate::screen;
use kept::Kept;
use mbase::{Error, Res};
use mkernel::{Access, Tx, Vals};

/// The record to read, or a new record to edit.
pub fn show(ask: &Ask, tx: &mut Tx, reply: &mut Reply, place: &FormPlace) -> Res<()> {
    let view = ask.views.form(&place.model)?;
    let Some(id) = place.id else {
        return start(ask, tx, reply, place);
    };
    screen::must_see(tx, &place.model, id)?;
    reply.page(reading::page(ask, tx, view, place, id)?);
    Ok(())
}

/// The same record with inputs.
pub fn edit(ask: &Ask, tx: &mut Tx, reply: &mut Reply, place: &FormPlace) -> Res<()> {
    let view = ask.views.form(&place.model)?;
    let Some(id) = place.id else {
        return start(ask, tx, reply, place);
    };
    screen::must_see(tx, &place.model, id)?;
    if !tx.may_record(&place.model, id, Access::Update)? {
        return Err(Error::Access("이 문서를 고칠 권한이 없습니다.".to_string()));
    }
    draft::must_be_open(tx, view, id)?;
    open(ask, tx, reply, place, Vals::new())
}

/// A new record of the model of `ask.here`, which is a list or a form. The defaults of the list apply.
pub fn new(ask: &Ask, tx: &mut Tx, reply: &mut Reply) -> Res<()> {
    let place = match &ask.here {
        Place::List(list) => FormPlace {
            model: ask.views.list(&list.key)?.model.clone(),
            id: None,
            list: list.key.clone(),
        },
        Place::Form(form) => FormPlace {
            id: None,
            ..form.clone()
        },
        Place::Home | Place::Report(_) => {
            return Err(Error::Invalid(
                "이 화면에서는 새로 만들 수 없습니다.".to_string(),
            ));
        }
    };
    start(ask, tx, reply, &place)
}

/// Opens a new record.
fn start(ask: &Ask, tx: &mut Tx, reply: &mut Reply, place: &FormPlace) -> Res<()> {
    let view = ask.views.form(&place.model)?;
    if !view.can_create || !tx.may(&place.model, Access::Create)? {
        return Err(Error::Access("새로 만들 권한이 없습니다.".to_string()));
    }
    let mut defaults = Vals::new();
    if let Ok(from) = ask.views.list(&place.list)
        && from.model == place.model
        && list::may_see(tx, from)?
    {
        defaults = from.defaults.clone();
    }
    open(ask, tx, reply, place, defaults)
}

fn open(ask: &Ask, tx: &mut Tx, reply: &mut Reply, place: &FormPlace, defaults: Vals) -> Res<()> {
    let view = ask.views.form(&place.model)?;
    let mut form = draft::opened(tx, view, place, defaults)?;
    reply.page(editing::page(ask, tx, place, &mut form, "", false)?);
    tell(reply, &form.notices);
    Ok(())
}

fn tell(reply: &mut Reply, notices: &[String]) {
    for text in notices {
        reply.notice(Tone::Info, text);
    }
}

/// Computes the form again after an input and sends what became different. The ids of lines stay as they are. What was
/// changed is found by comparing, so `_change` isn't needed and nothing is lost if an event is.
pub fn change(
    ask: &Ask,
    tx: &mut Tx,
    reply: &mut Reply,
    place: &FormPlace,
    _change: &Change,
) -> Res<()> {
    let view = ask.views.form(&place.model)?;
    let kept = Kept::of_place(tx, ask.main, place)?;
    let mut form = draft::filled(ask, tx, view, kept, &[])?;
    let missing = save::still_missing(tx, &form, ask.main)?;
    form.wrong.extend(missing);
    let had_errors = ask
        .main
        .get("notice")
        .and_then(|notice| notice.as_str())
        .is_some_and(|notice| notice.starts_with(save::LOOK_AT_ERRORS));
    let notice = match save::refusal(&form.refused) {
        Some(text) => text,
        None if had_errors && !form.wrong.is_empty() => save::LOOK_AT_ERRORS.to_string(),
        None => String::new(),
    };
    update::send(ask, tx, reply, place, &mut form, &notice)?;
    tell(reply, &form.notices);
    Ok(())
}

/// Saves and shows the record. On wrong values it keeps the screen and sends the errors.
pub fn save(ask: &Ask, tx: &mut Tx, reply: &mut Reply, place: &FormPlace) -> Res<()> {
    let view = ask.views.form(&place.model)?;
    let Some(stored) = save::store(ask, tx, reply, view, place)? else {
        return Ok(());
    };
    run::show_saved(&run::at(ask, place, stored.id), tx, reply, place)?;
    reply.notice(Tone::Good, "저장했습니다.");
    Ok(())
}

/// Back to the record, or to the list if it was a new one or has been deleted meanwhile.
pub fn discard(ask: &Ask, tx: &mut Tx, reply: &mut Reply, place: &FormPlace) -> Res<()> {
    let here = Place::Form(place.clone());
    if place.id.is_some() && screen::may_visit(ask, tx, &here)? {
        return show(ask, tx, reply, place);
    }
    run::leave(ask, tx, reply, place)
}

/// Runs an action of the record, or opens the dialog that its button `asks`. If the form is being edited, it is saved
/// first, in the same transaction. The names `@copy`, `@delete`, `@archive` and `@restore` are for what every record can
/// do; no action of a module has an `@`.
pub fn run(
    ask: &Ask,
    tx: &mut Tx,
    reply: &mut Reply,
    place: &FormPlace,
    action: &str,
    value: &str,
) -> Res<()> {
    let view = ask.views.form(&place.model)?;
    run::action(ask, tx, reply, view, place, action, value)
}

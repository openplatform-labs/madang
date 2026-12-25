//! The buttons of a form.

use super::header::{ARCHIVE, COPY, DELETE, RESTORE, home_list, may_run};
use super::save;
use crate::a2ui::Tone;
use crate::ask::Ask;
use crate::desk::OpenDialog;
use crate::place::{FormPlace, Place};
use crate::reply::Reply;
use crate::spot::{options, spot};
use crate::views::FormView;
use crate::{dialog, screen};
use mbase::{Error, Res};
use mkernel::{Access, Domain, Kind, Tx, Vals, Value, vals};

/// Runs an action of the record, or opens the dialog that its button `asks`. A form that is being edited is saved first,
/// in the same transaction: if the action fails, nothing is saved either.
pub fn action(
    ask: &Ask,
    tx: &mut Tx,
    reply: &mut Reply,
    view: &FormView,
    place: &FormPlace,
    name: &str,
    value: &str,
) -> Res<()> {
    let is_editing = !ask.main.is_null();
    if name.starts_with('@') {
        if is_editing {
            return Err(Error::Invalid("먼저 저장하거나 되돌리십시오.".to_string()));
        }
        return for_every_record(ask, tx, reply, view, place, name);
    }
    let is_hidden = |(action, when): &(String, Domain)| action == name && *when == Domain::All;
    if view.hidden.iter().any(is_hidden) {
        return Err(not_here());
    }
    let mut stored = None;
    if is_editing {
        let Some(done) = save::store(ask, tx, reply, view, place)? else {
            return Ok(());
        };
        stored = Some(done);
    }
    let id = match (&stored, place.id) {
        (Some(stored), _) => stored.id,
        (None, Some(id)) => id,
        (None, None) => return Err(not_here()),
    };
    let ask = at(ask, place, id);
    if stored.as_ref().is_some_and(|stored| stored.is_repeated) {
        // The first press has done it all.
        return show_saved(&ask, tx, reply, place);
    }
    screen::must_see(tx, &view.model, id)?;
    let offered = tx.actions(&view.model, id)?;
    let Some(action) = offered.iter().find(|action| action.name == name) else {
        let known = tx.registry().model(&view.model)?.action(name);
        let action = known.ok_or_else(not_here)?;
        let text = format!(
            "'{}'은(는) 지금 할 수 없습니다. 문서의 상태를 확인하십시오.",
            action.label
        );
        if is_editing {
            return Err(Error::Invalid(text));
        }
        // Somebody else was quicker, so show what the record is like now.
        reply.notice(Tone::Bad, &text);
        return screen::refresh(&ask, tx, reply);
    };
    if let Some(dialog) = ask.views.button(&view.model, &action.name).asks {
        screen::refresh(&ask, tx, reply)?;
        let open = OpenDialog {
            name: dialog,
            model: view.model.clone(),
            ids: vec![id],
            args: vals! {},
            rows: Vec::new(),
            below: ask.here.clone(),
        };
        dialog::open(&ask, tx, reply, open)?;
    } else {
        let args = arguments(tx, view, &action.name, value)?;
        let outcome = tx.run_action(&view.model, &action.name, &[id], &args)?;
        screen::after(&ask, tx, reply, &view.model, &[id], outcome)?;
    }
    Ok(())
}

/// Shows the record, or the list if the user may not see it any more, such as a document that was handed over.
pub fn show_saved(ask: &Ask, tx: &mut Tx, reply: &mut Reply, place: &FormPlace) -> Res<()> {
    if screen::may_visit(ask, tx, &ask.here)? {
        screen::refresh(ask, tx, reply)
    } else {
        leave(ask, tx, reply, place)
    }
}

/// The same request on the page of the saved record.
pub fn at<'a>(ask: &Ask<'a>, place: &FormPlace, id: i64) -> Ask<'a> {
    Ask {
        views: ask.views,
        rid: ask.rid,
        here: Place::Form(FormPlace {
            id: Some(id),
            ..place.clone()
        }),
        main: ask.main,
        dialog: ask.dialog,
        desk: ask.desk,
        secrets: ask.secrets,
    }
}

/// Only the action of the state line takes a value: the state that was pressed.
fn arguments(tx: &mut Tx, view: &FormView, action: &str, value: &str) -> Res<Vals> {
    let Some(track) = &view.track else {
        return Ok(Vals::new());
    };
    if track.action.as_deref() != Some(action) || value.is_empty() {
        return Ok(Vals::new());
    }
    let refused = || Error::Invalid("고를 수 없는 상태입니다.".to_string());
    let field = spot(tx.registry(), &view.model, &track.field)?.field;
    let value = match &field.kind {
        Kind::One { to } => {
            let id: i64 = value.parse().map_err(|_| refused())?;
            if !tx.may_record(to, id, Access::Read)? {
                return Err(refused());
            }
            Value::Ref(id)
        }
        _ if options(field).iter().any(|(option, _)| option == value) => {
            Value::Text(value.to_string())
        }
        _ => return Err(refused()),
    };
    Ok(vals! { "value" => value })
}

fn for_every_record(
    ask: &Ask,
    tx: &mut Tx,
    reply: &mut Reply,
    view: &FormView,
    place: &FormPlace,
    name: &str,
) -> Res<()> {
    let id = place.id.ok_or_else(not_here)?;
    let model = view.model.as_str();
    screen::must_see(tx, model, id)?;
    if !may_run(tx, view, id, name)? {
        return Err(not_here());
    }
    match name {
        COPY => {
            let copy = tx.copy(model, id, Vals::new())?;
            reply.notice(Tone::Good, "복사했습니다.");
            screen::refresh(&at(ask, place, copy), tx, reply)
        }
        ARCHIVE | RESTORE => {
            let is_active = name == RESTORE;
            tx.set(model, id, "active", is_active)?;
            let text = if is_active {
                "되살렸습니다."
            } else {
                "보관했습니다."
            };
            reply.notice(Tone::Good, text);
            screen::refresh(ask, tx, reply)
        }
        DELETE => {
            tx.delete(model, &[id])?;
            reply.notice(Tone::Good, "삭제했습니다.");
            leave(ask, tx, reply, place)
        }
        _ => Err(not_here()),
    }
}

/// To the list that the form belongs to.
pub fn leave(ask: &Ask, tx: &mut Tx, reply: &mut Reply, place: &FormPlace) -> Res<()> {
    let list = home_list(ask, tx, place)?;
    let to = list.map_or(Place::Home, |list| Place::list(&list.key));
    screen::show(ask, tx, reply, &to)
}

fn not_here() -> Error {
    Error::Invalid("이 문서에서는 할 수 없습니다.".to_string())
}

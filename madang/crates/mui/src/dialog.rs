//! Questions before an action.
//!
//! `answers::inputs` shows the params at `paths::answers`, and `answers::read` reads them.

use crate::a2ui::{
    ActionButton, Column, Dialog, DialogSize, Event, Id, Named, Notice, Section, SurfaceId, Tone,
    Ui, Variant,
};
use crate::answers::{self, Asker};
use crate::ask::Ask;
use crate::desk::{OpenDialog, outdated};
use crate::place::Place;
use crate::reply::Reply;
use crate::views::{DialogView, Param, ParamKind};
use crate::{act, paths, screen};
use mbase::{Error, Json, Res};
use mkernel::{Action, Domain, Tx, Vals};

const LOOK_AT_ERRORS: &str = "표시한 곳을 고쳐 주십시오.";

/// Opens a dialog for these records. The surface sends its data model, and has `paths::errors` and `paths::notice`.
pub fn open(ask: &Ask, tx: &mut Tx, reply: &mut Reply, dialog: OpenDialog) -> Res<()> {
    let view = ask.views.dialog(&dialog.name)?;
    if view.model != dialog.model {
        return Err(Error::Bug(format!(
            "{} 대화상자는 {}의 것이 아닙니다.",
            view.name, dialog.model
        )));
    }
    let offered = offered(tx, view, &dialog.ids)?;
    let Some((last, others)) = offered.split_last() else {
        return Err(Error::Invalid(
            "지금은 할 수 없습니다. 문서의 상태를 확인하십시오.".to_string(),
        ));
    };
    let given = match view.prefill {
        Some(prefill) => prefill(tx, &dialog.ids, &dialog.args)?,
        None => dialog.args.clone(),
    };
    let params = asked(tx, view, &dialog.ids)?;
    let title = title(tx, view, &dialog.ids)?;
    let note = match dialog.ids.as_slice() {
        [_, _, ..] if !view.note_for_many.is_empty() => view.note_for_many.as_str(),
        _ => view.note.as_str(),
    };
    let subject = subject(tx, &dialog)?;
    let values = answers::start(tx, &params, given)?;
    let below = dialog.below.clone();
    let number = ask.desk.open_dialog(OpenDialog {
        rows: answers::known_rows(&params, &values),
        ..dialog
    });
    let mut ui = Ui::new();
    let mut buttons = vec![way_back(&mut ui)];
    for (place, (action, label)) in others.iter().chain([last]).enumerate() {
        let mut button = ActionButton::new(label.as_str(), act::submit(&below, &number, action));
        if ask.views.button(&view.model, action).is_danger {
            button = button.variant(Variant::Danger);
        } else if place == others.len() {
            button = button.variant(Variant::Primary);
        }
        buttons.push(ui.add(&format!("run_{action}"), button));
    }
    let text = ui.put(paths::notice(), String::new());
    let notice = ui.add("notice", Notice::new(text).tone(Tone::Bad.as_str()));
    let mut body = vec![notice];
    let asker = Asker::Dialog(&view.name);
    let inputs = answers::inputs(&mut ui, tx, asker, &params, &values, None)?;
    if !inputs.is_empty() {
        body.push(ui.add("inputs", Section::new(inputs).columns(1usize)));
    }
    ui.put(paths::errors(), Named(Vec::new()));
    let body = ui.add("body", Column::new(body));
    let mut root = Dialog::new(title.as_str(), buttons, act::close_dialog())
        .size(view.size)
        .child(body);
    let note = match (subject.is_empty(), note.is_empty()) {
        (false, false) => format!("{subject}: {note}"),
        _ => format!("{subject}{note}"),
    };
    if !note.is_empty() {
        root = root.note(note.as_str());
    }
    reply.open_dialog(ui.surface(SurfaceId::Dialog, root).sends_data());
    Ok(())
}

/// Which record it is about, where the screen below has several. On its own form nobody needs to be told.
fn subject(tx: &mut Tx, dialog: &OpenDialog) -> Res<String> {
    match dialog.ids.as_slice() {
        [id] if !matches!(dialog.below, Place::Form(_)) => tx.label(&dialog.model, *id),
        _ => Ok(String::new()),
    }
}

/// What it asks about these records.
fn asked(tx: &mut Tx, view: &DialogView, ids: &[i64]) -> Res<Vec<Param>> {
    let mut found = Vec::new();
    for param in &view.params {
        if !holds(tx, &view.model, ids, &param.when)? {
            continue;
        }
        let mut param = param.clone();
        if let ParamKind::Table(columns) = &mut param.kind {
            let mut kept = Vec::new();
            for column in columns.iter() {
                if holds(tx, &view.model, ids, &column.when)? {
                    kept.push(column.clone());
                }
            }
            *columns = kept;
        }
        found.push(param);
    }
    Ok(found)
}

fn title(tx: &mut Tx, view: &DialogView, ids: &[i64]) -> Res<String> {
    for (condition, title) in &view.titles {
        if holds(tx, &view.model, ids, condition)? {
            return Ok(title.clone());
        }
    }
    Ok(view.title.clone())
}

fn holds(tx: &mut Tx, model: &str, ids: &[i64], condition: &Domain) -> Res<bool> {
    for id in ids {
        if !tx.sudo(|tx| tx.matches(model, *id, condition))? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Asks the question of an action where no button of it was pressed, so the browser can't ask. `yes` is the event that
/// runs it, and `subject` the name of the record.
pub fn question(
    ask: &Ask,
    reply: &mut Reply,
    model: &str,
    action: &Action,
    subject: String,
    yes: Event,
) {
    let mut ui = Ui::new();
    let subject = ui.put(paths::subject(), subject);
    let back = way_back(&mut ui);
    let variant = if ask.views.button(model, &action.name).is_danger {
        Variant::Danger
    } else {
        Variant::Primary
    };
    let yes = ActionButton::new(action.label.as_str(), yes).variant(variant);
    let yes = ui.add("yes", yes);
    let buttons = vec![back, yes];
    let dialog = Dialog::new(action.question.as_str(), buttons, act::close_dialog())
        .size(DialogSize::Small)
        .note(subject);
    reply.open_dialog(ui.surface(SurfaceId::Dialog, dialog));
}

/// Not "취소": the dialog may be about cancelling something.
fn way_back(ui: &mut Ui) -> Id {
    ui.add("cancel", ActionButton::new("돌아가기", act::close_dialog()))
}

/// The buttons whose action the user can run on all of these records.
fn offered(tx: &mut Tx, view: &DialogView, ids: &[i64]) -> Res<Vec<(String, String)>> {
    let mut found: Vec<(String, String)> = view
        .buttons
        .iter()
        .map(|button| (button.action.clone(), button.label.clone()))
        .collect();
    for id in ids {
        let actions = tx.actions(&view.model, *id)?;
        found.retain(|(name, _)| actions.iter().any(|action| action.name == *name));
    }
    Ok(found)
}

/// Runs the action of a button, one of `DialogView::buttons`, with the answers and `OpenDialog::args`. Wrong answers
/// keep the dialog open and send errors. After a good one, it is closed and `screen::after` shows what came of it.
pub fn submit(ask: &Ask, tx: &mut Tx, reply: &mut Reply, dialog: &str, action: &str) -> Res<()> {
    let open = ask.desk.dialog(dialog)?;
    let view = ask.views.dialog(&open.name)?;
    if !view.buttons.iter().any(|button| button.action == action) {
        return Err(Error::Invalid(
            "이 대화상자에서는 할 수 없습니다.".to_string(),
        ));
    }
    for id in &open.ids {
        screen::must_see(tx, &open.model, *id)?;
    }
    let sent = ask.dialog.get("answers").unwrap_or(&Json::Null);
    if !answers::has_rows(sent, &open.rows) {
        return Err(outdated());
    }
    let params = asked(tx, view, &open.ids)?;
    let read = answers::read(tx, &params, sent, ask.secrets)?;
    if !read.errors.0.is_empty() {
        refuse(reply, read.errors, LOOK_AT_ERRORS);
        return Ok(());
    }
    let mut args = open.args.clone();
    for (name, value) in read.vals.iter() {
        args.put(name, value.clone());
    }
    match tx.attempt(|tx| run(ask, tx, &open, action, &args)) {
        Ok(done) => {
            *reply = done;
            ask.desk.forget_dialog(dialog);
            Ok(())
        }
        Err(error @ (Error::Bug(_) | Error::Storage(_))) => Err(error),
        Err(error) => {
            let text = error.user_message();
            let errors = answers::blamed(&params, &args, &text);
            if errors.0.is_empty() {
                refuse(reply, errors, &text);
            } else {
                refuse(reply, errors, LOOK_AT_ERRORS);
            }
            Ok(())
        }
    }
}

/// The browser puts the focus on the first input with an error.
fn refuse(reply: &mut Reply, errors: Named<String>, notice: &str) {
    reply.set_dialog(&paths::errors(), &errors);
    reply.set_dialog(&paths::notice(), &notice.to_string());
}

/// Everything that can fail, so that a dialog whose action was taken back stays open with its answers.
fn run(ask: &Ask, tx: &mut Tx, open: &OpenDialog, action: &str, args: &Vals) -> Res<Reply> {
    let mut reply = Reply::new();
    reply.close_dialog();
    let outcome = tx.run_action(&open.model, action, &open.ids, args)?;
    let ask = Ask {
        views: ask.views,
        rid: ask.rid,
        here: open.below.clone(),
        main: ask.main,
        dialog: ask.dialog,
        desk: ask.desk,
        secrets: ask.secrets,
    };
    screen::after(&ask, tx, &mut reply, &open.model, &open.ids, outcome)?;
    Ok(reply)
}

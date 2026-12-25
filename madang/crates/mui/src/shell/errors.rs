//! How the user hears that something didn't work.

use crate::a2ui::{ActionButton, Column, Notice, PageHeader, SurfaceId, Tone, Ui, Variant};
use crate::act::What;
use crate::ask::Ask;
use crate::place::Place;
use crate::reply::{Page, Reply};
use crate::{act, paths};
use mbase::Error;
use mbase::platform::log;

/// The same for what isn't there and for what the user may not see.
pub const GONE: &str = "지워졌거나, 주소가 바뀌었거나, 볼 권한이 없습니다.";

/// Our own mistakes go to the log; those of users don't.
pub fn note(error: &Error) {
    if matches!(error, Error::Bug(_) | Error::Overflow | Error::Storage(_)) {
        log("error", &error.to_string());
    }
}

/// The answer to a request that has failed. Nothing of it was kept.
pub fn explain(ask: &Ask, reply: &mut Reply, what: &What, error: &Error) {
    match what {
        What::Go(place) => reply.page(page(place, error)),
        What::Lost => reply.page(page(&Place::Home, error)),
        What::Submit { .. } => in_dialog(reply, error),
        _ if is_answer(what) => {
            reply.close_dialog();
            reply.notice(Tone::Bad, &error.user_message());
        }
        _ if is_editing(ask) => reply.set(&paths::notice(), &error.user_message()),
        _ => reply.notice(Tone::Bad, &error.user_message()),
    }
}

/// It came from the dialog with the question of an action.
fn is_answer(what: &What) -> bool {
    match what {
        What::Run(run) => run.value == act::YES,
        What::Move(moved) => moved.is_confirmed,
        _ => false,
    }
}

/// Only a form that is being edited sends its data.
fn is_editing(ask: &Ask) -> bool {
    matches!(ask.here, Place::Form(_)) && !ask.main.is_null()
}

pub fn in_dialog(reply: &mut Reply, error: &Error) {
    reply.set_dialog(&paths::notice(), &error.user_message());
}

/// Instead of a screen that can't be shown. A record that the user may not see is as good as not there, so both have
/// the same words.
pub fn page(place: &Place, error: &Error) -> Page {
    let (title, text) = match error {
        Error::NotFound(_) | Error::Access(_) => ("찾을 수 없습니다", GONE.to_string()),
        _ => ("화면을 열지 못했습니다", error.user_message()),
    };
    let mut ui = Ui::new();
    let header = ui.add("header", PageHeader::new(title));
    let text = ui.put(paths::notice(), text);
    let home = ActionButton::new("오늘 화면으로", act::go(&Place::Home)).variant(Variant::Primary);
    let home = ui.add("home", home);
    let notice = Notice::new(text)
        .tone(Tone::Warn.as_str())
        .actions(vec![home]);
    let notice = ui.add("notice", notice);
    Page {
        place: place.clone(),
        title: title.to_string(),
        active: String::new(),
        surface: ui.surface(SurfaceId::Main, Column::new(vec![header, notice])),
    }
}

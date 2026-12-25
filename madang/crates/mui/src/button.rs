//! The button of an action, the same on every screen.

use crate::a2ui::{ActionButton, Event, Variant};
use crate::views::Views;
use mbase::Res;
use mkernel::{Action, Tx};

/// `event` is what a press sends, from `act::run_rows`. If the button `asks` for a dialog, the handler of the event opens
/// it. If the action has a question, the browser asks it first.
pub fn action(views: &Views, model: &str, action: &Action, event: Event) -> ActionButton {
    named(views, model, action, action.label.as_str(), event)
}

/// The same on the page of a record, where the button may have words of its own.
pub fn of_record(
    views: &Views,
    tx: &mut Tx,
    model: &str,
    id: i64,
    action: &Action,
    event: Event,
) -> Res<ActionButton> {
    let label = label(views, tx, model, id, action)?;
    Ok(named(views, model, action, &label, event))
}

pub fn label(views: &Views, tx: &mut Tx, model: &str, id: i64, action: &Action) -> Res<String> {
    for (condition, label) in views.button(model, &action.name).labels {
        if tx.sudo(|tx| tx.matches(model, id, &condition))? {
            return Ok(label);
        }
    }
    Ok(action.label.clone())
}

fn named(views: &Views, model: &str, action: &Action, label: &str, event: Event) -> ActionButton {
    let look = views.button(model, &action.name);
    let mut button = ActionButton::new(label, event);
    if let Some(icon) = look.icon {
        button = button.icon(icon);
    }
    if look.is_danger {
        button = button.variant(Variant::Danger);
    }
    if !action.question.is_empty() && look.asks.is_none() {
        button = button.confirm(action.question.as_str());
    }
    button
}

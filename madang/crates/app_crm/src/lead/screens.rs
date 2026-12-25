mod dialogs;
mod form;
mod lists;

use super::{LOST, MODEL, OPEN, WON};
use crate::own_or_nobodys;
use mkernel::{Domain, field, today};
use mui::*;

/// All open work with a date, chances and inquiries alike.
pub(crate) const STEPS: &str = "crm.step";
pub(crate) const INQUIRIES: &str = "crm.inquiry";

pub(crate) fn screens(s: &mut Screens) {
    s.tones(
        MODEL,
        "state",
        &[(OPEN, Tone::Info), (WON, Tone::Good), (LOST, Tone::Neutral)],
    );
    s.tones(MODEL, "next_state", &[("none", Tone::Warn)]);
    s.tones(
        MODEL,
        "kind",
        &[("inquiry", Tone::Warn), ("chance", Tone::Info)],
    );
    lists::screens(s);
    form::screens(s);
    dialogs::screens(s);
}

/// What the user can do something about: it is theirs, or nobody's and waits for somebody.
fn mine_to_do() -> Domain {
    field("state").eq(OPEN).and(own_or_nobodys())
}

fn is_due() -> Domain {
    field("next_date").le(today())
}

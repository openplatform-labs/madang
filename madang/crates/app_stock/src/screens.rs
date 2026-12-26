//! What the people in the warehouse see.

mod changes;
mod counts;
mod dialogs;
mod home;
mod setup;
mod stock;
mod transfers;

use crate::{count, moves, report, transfer};
use mui::*;

/// The group of the rail for warehouses and places.
const SETUP: &str = "stock.setup";

/// What is decided at the administration.
pub(crate) fn admin(s: &mut Screens) {
    changes::admin(s);
}

pub(crate) fn screens(s: &mut Screens) {
    let tones = [
        ("waiting", Tone::Warn),
        ("partial", Tone::Warn),
        ("ready", Tone::Info),
        ("done", Tone::Good),
    ];
    s.tones(transfer::MODEL, "state", &tones);
    s.tones(moves::MODEL, "state", &tones);
    s.tones(
        count::MODEL,
        "state",
        &[("counted", Tone::Warn), ("done", Tone::Good)],
    );
    transfers::screens(s);
    stock::screens(s);
    counts::screens(s);
    report::screens(s);
    setup::screens(s);
    dialogs::screens(s);
    changes::screens(s);
    home::screens(s);
}

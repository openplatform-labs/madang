//! What the people who buy see.

mod changes;
mod dialogs;
mod home;
mod lines;
mod orders;

use crate::{order, report};
use mui::*;

/// The place in the rail.
pub(crate) const STAGE: &str = "purchase";

/// What is decided at the administration.
pub(crate) fn admin(s: &mut Screens) {
    changes::admin(s);
}

pub(crate) fn screens(s: &mut Screens) {
    s.tones(
        order::MODEL,
        "state",
        &[
            ("sent", Tone::Info),
            ("to_approve", Tone::Warn),
            ("confirmed", Tone::Good),
        ],
    );
    s.tones(
        order::MODEL,
        "receipt_state",
        &[
            ("pending", Tone::Neutral),
            ("partial", Tone::Warn),
            ("full", Tone::Good),
        ],
    );
    s.tones(
        order::MODEL,
        "invoice_state",
        &[
            ("to_bill", Tone::Warn),
            ("refund", Tone::Warn),
            ("billed", Tone::Good),
        ],
    );
    orders::screens(s);
    lines::screens(s);
    dialogs::screens(s);
    report::screens(s);
    changes::screens(s);
    home::screens(s);
}

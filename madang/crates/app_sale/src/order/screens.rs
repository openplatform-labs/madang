mod form;
mod lists;

pub(crate) use form::{delivered, invoiced, paid};

use super::{CONFIRMED, DRAFT, MODEL, SENT, dialogs, mail};
use mui::*;

/// The names of the lists.
pub(crate) const QUOTES: &str = "sale.quote";
pub(crate) const ORDERS: &str = "sale.order";
pub(crate) const LINES: &str = "sale.order.line";

pub(crate) fn screens(s: &mut Screens) {
    s.tones(
        MODEL,
        "state",
        &[
            (DRAFT, Tone::Neutral),
            (SENT, Tone::Info),
            (CONFIRMED, Tone::Good),
        ],
    );
    s.tones(
        MODEL,
        "delivery_state",
        &[
            ("none", Tone::Neutral),
            ("waiting", Tone::Neutral),
            ("partial", Tone::Warn),
            ("full", Tone::Good),
        ],
    );
    s.tones(
        MODEL,
        "invoice_state",
        &[
            ("waiting", Tone::Neutral),
            ("due", Tone::Warn),
            ("refund", Tone::Bad),
            ("done", Tone::Good),
            ("closed", Tone::Neutral),
        ],
    );
    lists::screens(s);
    form::screens(s);
    dialogs::screens(s);
    mail::screens(s);
}

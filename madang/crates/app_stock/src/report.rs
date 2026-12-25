//! Figures over time: what the stock was worth, and how it will develop.

mod forecast;
mod ledger;

use mbase::Dec;
use mui::{ReportCell, Screens};

pub(crate) fn screens(s: &mut Screens) {
    ledger::screens(s);
    forecast::screens(s);
}

/// With as many digits as it has, like in the lists. Goods are counted in pieces and weighed in grams.
fn quantity(value: Dec) -> ReportCell {
    ReportCell::Text(value.shown())
}

//! The storms of `app_purchase` with entries for everything that happens to the stock.

use crate::books::{clears, full};
use crate::storm::storms;
use mbase::Res;

#[test]
fn a_first_storm() -> Res<()> {
    storms(1000..1010, 150, full, clears)
}

#[test]
fn a_second_storm() -> Res<()> {
    storms(1100..1110, 150, full, clears)
}

#[test]
fn a_third_storm() -> Res<()> {
    storms(1200..1210, 150, full, clears)
}

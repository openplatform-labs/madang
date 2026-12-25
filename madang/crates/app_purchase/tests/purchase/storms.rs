//! The storms with this module alone.

use crate::agreement::holds;
use crate::setup::empty;
use crate::storm::storms;
use mbase::Res;

#[test]
fn a_first_storm() -> Res<()> {
    storms(0..12, 150, empty, holds)
}

#[test]
fn a_second_storm() -> Res<()> {
    storms(100..112, 150, empty, holds)
}

#[test]
fn a_third_storm() -> Res<()> {
    storms(200..212, 150, empty, holds)
}

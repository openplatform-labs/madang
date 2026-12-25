//! The inputs for the params of a dialog or a report, and what the user has put in.

mod inputs;
mod read;

pub use inputs::{Asker, KnownRows, edited, inputs, known_rows, start};
pub use read::{Read, blamed, has_rows, read, read_place};

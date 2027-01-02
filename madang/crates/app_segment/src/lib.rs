//! Segments: the parts of a company whose results somebody answers for. Each line of the ledger that belongs to the
//! result says which segment it is of, so the segments together are always the company. Nothing is kept beside the
//! ledger. This module stands behind all others, and none of them knows it. `API.md` lists the models, the rules and what
//! always holds.

mod axis;
mod find;
pub mod first;
mod missing;
mod owner;
mod project;
mod report;
mod screens;
pub mod segment;
pub mod settings;
pub mod shift;

use mbase::{Error, Res};
use mkernel::*;
use mui::Module;

pub use axis::OF;
pub use find::RESULT;
pub use owner::OWNER;

pub const MODULE: Module = Module {
    models: register,
    screens: screens::screens,
    admin: mui::no_screens,
};

pub fn register(b: &mut Builder) -> Res<()> {
    segment::register(b)?;
    first::register(b)?;
    settings::register(b)?;
    project::register(b)?;
    shift::register(b)?;
    axis::register(b)?;
    owner::register(b)
}

fn refuse(text: &str) -> Error {
    Error::Invalid(text.to_string())
}

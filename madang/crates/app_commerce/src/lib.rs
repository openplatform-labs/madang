//! Customers who look and order by themselves. Their accounts have no right to anything: `desk` is the only way in for
//! them, looks at whose each record is, and tells what it was written to tell. An order of theirs is an ordinary sales
//! order. Nothing before this module knows it. `API.md` lists the models, the questions and what always holds.

mod cart;
pub mod channel;
pub mod desk;
pub mod evidence;
pub mod key;
pub mod mark;
pub mod member;
mod moving;
pub mod order;
pub mod quote;
mod screens;
pub mod site;

use mbase::{Error, Res};
use mkernel::Builder;
use mui::Module;

pub const MODULE: Module = Module {
    models: register,
    screens: screens::screens,
    admin: mui::no_screens,
};

pub fn register(b: &mut Builder) -> Res<()> {
    mark::register(b)?;
    channel::register(b)?;
    site::register(b)?;
    member::register(b)?;
    cart::register(b)?;
    order::register(b)?;
    quote::register(b)?;
    moving::register(b)?;
    key::register(b)?;
    evidence::register(b)?;
    b.seed(channel::seed);
    b.seed(moving::seed);
    Ok(())
}

fn refuse(text: &str) -> Error {
    Error::Invalid(text.to_string())
}

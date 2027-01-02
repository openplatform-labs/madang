//! Selling: quotations, orders, their deliveries and invoices, and down payments. `API.md` lists the models, the
//! functions and the places where later modules hook in.

pub mod billing;
pub mod check;
mod company;
pub mod credit;
mod delivery;
pub mod demo;
pub mod deposit;
mod home;
mod lead;
pub mod line;
pub mod order;
mod partner;
mod product;
mod report;

use mbase::{Error, Res};
use mkernel::{Builder, Tx};
use mui::{Module, Screens};

pub const MODULE: Module = Module {
    models: register,
    screens,
    admin,
};

pub fn register(b: &mut Builder) -> Res<()> {
    company::register(b)?;
    product::register(b)?;
    order::register(b)?;
    line::register(b)?;
    deposit::register(b)?;
    delivery::register(b)?;
    billing::register(b)?;
    lead::register(b)?;
    partner::register(b)?;
    credit::register(b)?;
    b.seed(seed);
    Ok(())
}

/// The order here is the order in the rail.
/// What is decided at the administration.
pub fn admin(s: &mut Screens) {
    company::admin(s);
}

pub fn screens(s: &mut Screens) {
    order::screens(s);
    line::screens(s);
    deposit::screens(s);
    report::screens(s);
    product::screens(s);
    partner::screens(s);
    credit::screens(s);
    lead::screens(s);
    delivery::screens(s);
    billing::screens(s);
    home::screens(s);
}

/// Where the lists stand in the rail.
pub(crate) const STAGE: &str = "sale";

fn seed(tx: &mut Tx) -> Res<()> {
    billing::seed(tx)
}

/// A mistake of the user, in words for the screen.
pub(crate) fn refuse(text: &str) -> Error {
    Error::Invalid(text.to_string())
}

/// A value that the model requires.
pub(crate) fn must<T>(value: Option<T>, what: &str) -> Res<T> {
    value.ok_or_else(|| refuse(&format!("'{what}'을(를) 정하십시오.")))
}

/// For what can be done with one record only.
pub(crate) fn one(ids: &[i64]) -> Res<i64> {
    match ids {
        [id] => Ok(*id),
        _ => Err(refuse("한 건씩 하십시오.")),
    }
}

/// Work on documents of other modules, which the user may have no right to: with the rights of the program, and as one,
/// so that hooks see its result and never what is half done.
pub(crate) fn work<'a, T, F: FnOnce(&mut Tx<'a>) -> Res<T>>(tx: &mut Tx<'a>, work: F) -> Res<T> {
    tx.together(|tx| tx.sudo(work))
}

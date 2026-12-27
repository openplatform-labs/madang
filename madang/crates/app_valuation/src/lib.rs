//! The stock in the books. Whenever the value of the stock changes, an entry of the general ledger says the same, so the
//! balance of the stock accounts is always the sum of `stock.value`. `API.md` says which accounts are used and what later
//! modules have to know.

mod accounts;
pub mod demo;
mod entries;
mod opening;
mod screens;

use mbase::{Dec, Error, Res};
use mkernel::*;
use mui::Module;

pub const MODULE: Module = Module {
    models: register,
    screens: screens::screens,
    admin: mui::no_screens,
};

pub use accounts::balances;
pub use entries::{COUNTER, OWN};

pub fn register(b: &mut Builder) -> Res<()> {
    entries::register(b)?;
    accounts::register(b)?;
    b.seed(opening::seed);
    Ok(())
}

pub(crate) fn must<T>(value: Option<T>, label: &str) -> Res<T> {
    value.ok_or_else(|| Error::Invalid(format!("'{label}'을(를) 정하십시오.")))
}

/// A line of an entry: above zero a debit, below zero a credit.
pub(crate) fn side(account: i64, amount: Dec, name: &str) -> Res<Vals> {
    let (kind, size) = if amount.is_negative() {
        ("credit", amount.neg()?)
    } else {
        ("debit", amount)
    };
    Ok(vals! { "account_id" => account, kind => size, "name" => name })
}

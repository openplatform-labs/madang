//! The invoices of orders. `app_account` keeps them; every item knows its line, its order or its down payment, and all
//! that an order says about invoices is counted from there.

mod advance;
mod drafts;
mod entries;
mod make;
mod screens;
mod share;

pub use advance::{charge, most};
pub(crate) use drafts::{drop_drafts, has_posted};
pub(crate) use entries::{as_seen, much_of, quantity_of, register, seed, signed};
pub use make::{Bill, Deposits, Preview, create, due, preview};
pub(crate) use screens::screens;
pub(crate) use share::{slack, title};

use mbase::{Dec, Res};

/// How much of the open down payments the next invoice has to take off, if the lines are worth `value` with it: nothing
/// as long as the order can still bear both, and all of it in the end, when `value` has reached the `goal`. One that
/// was taken off and then cancelled is less than nothing, and is charged again.
pub(crate) fn deduction(value: Dec, open: Dec, goal: Dec) -> Res<Dec> {
    if !open.is_positive() {
        return Ok(open);
    }
    let over = value.add(open)?.sub(goal)?;
    Ok(over.max(Dec::ZERO).min(open))
}

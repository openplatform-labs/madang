//! What is where, and what comes and goes: warehouses, stock, transfers, lots, counts, reorder rules and the value of
//! the stock. `API.md` lists the models, the functions and the places where later modules hook in.

pub mod check;
pub mod complete;
pub mod count;
pub mod demo;
mod entry;
pub mod levels;
mod line;
pub mod location;
pub mod lot;
pub mod moves;
pub mod offers;
mod pick;
pub mod plan;
mod product;
pub mod quant;
mod release;
pub mod reorder;
mod report;
mod reserve;
pub mod returns;
mod screens;
mod setting;
pub mod shift;
mod state;
pub mod steps;
pub mod transfer;
mod unit;
pub mod value;
pub mod warehouse;

use app_base::{PRODUCT_MANAGER, user};
use mbase::{Error, Res};
use mkernel::*;
use mui::Module;

pub const MODULE: Module = Module {
    models: register,
    screens: screens::screens,
    admin: screens::admin,
};

/// Receives, ships, moves, counts and scraps goods.
pub const USER: &str = "stock.user";
/// Sets up warehouses and reorder rules, posts counts and sees what the stock is worth.
pub const MANAGER: &str = "stock.manager";

pub fn register(b: &mut Builder) -> Res<()> {
    b.group(USER, "창고", &[app_base::USER]);
    b.group(MANAGER, "창고 관리", &[USER, PRODUCT_MANAGER]);
    location::register(b)?;
    warehouse::register(b)?;
    lot::register(b)?;
    quant::register(b)?;
    transfer::register(b)?;
    moves::register(b)?;
    line::register(b)?;
    value::register(b)?;
    shift::register(b)?;
    count::register(b)?;
    product::register(b)?;
    unit::register(b)?;
    reorder::register(b)?;
    setting::register(b)?;
    offers::register(b);
    b.seed(seed);
    Ok(())
}

fn seed(tx: &mut Tx) -> Res<()> {
    location::seed(tx)?;
    warehouse::seed(tx)?;
    user::explain_groups(
        tx,
        &[
            (USER, "입고, 출고, 이동, 실사, 폐기를 합니다."),
            (
                MANAGER,
                "창고와 보충 규칙을 정하고 실사를 확정합니다. 재고 금액도 봅니다.",
            ),
        ],
    )?;
    tx.seed_once("stock.admin", admin)
}

fn admin(tx: &mut Tx) -> Res<()> {
    user::give_admin(tx, &[MANAGER])
}

/// Work on the stock: with the rights of the program, and as one, so that hooks never see goods that have left one place
/// and not reached the other.
pub(crate) fn work<'a, T, F: FnOnce(&mut Tx<'a>) -> Res<T>>(tx: &mut Tx<'a>, work: F) -> Res<T> {
    tx.together(|tx| tx.sudo(work))
}

/// A mistake of the user, in words for the screen.
pub(crate) fn refuse(text: &str) -> Error {
    Error::Invalid(text.to_string())
}

/// A link that the model requires.
pub(crate) fn must(link: Option<i64>, what: &str) -> Res<i64> {
    link.ok_or_else(|| refuse(&format!("'{what}'을(를) 정하십시오.")))
}

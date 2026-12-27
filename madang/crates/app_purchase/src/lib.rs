//! Buying: requests for prices, orders and their approval, what arrives for them, and the bills of the vendors. It plans
//! receipts with `app_stock` and drafts bills with `app_account`. `API.md` lists the models, the functions and the places
//! where later modules hook in.

pub mod bill;
pub mod company;
pub mod demo;
pub mod gap;
pub mod line;
pub mod order;
mod partner;
mod product;
pub mod receipt;
pub mod reorder;
mod report;
mod screens;

use app_base::{COST, PARTNER_MANAGER, PRODUCT_MANAGER, user};
use mbase::{Error, Res};
use mkernel::*;
use mui::Module;

pub const MODULE: Module = Module {
    models: register,
    screens: screens::screens,
    admin: screens::admin,
};

/// Asks for prices, orders, and passes on the bills of the vendors.
pub const USER: &str = "purchase.user";
/// Approves what is above the limit of the company.
pub const MANAGER: &str = "purchase.manager";

pub fn register(b: &mut Builder) -> Res<()> {
    b.group(USER, "구매", &[PARTNER_MANAGER, COST]);
    b.group(MANAGER, "구매 관리", &[USER, PRODUCT_MANAGER]);
    company::register(b)?;
    product::register(b)?;
    order::register(b)?;
    line::register(b)?;
    // What a single product costs. Whole orders are a matter of the permission that a module asks for.
    b.secret(
        line::MODEL,
        &[
            "list_price",
            "list_discount",
            "unit_price",
            "discount",
            "untaxed",
            "tax",
            "total",
            "book_untaxed",
        ],
    );
    receipt::register(b)?;
    bill::register(b)?;
    gap::register(b)?;
    reorder::register(b)?;
    partner::register(b)?;
    b.seed(seed);
    Ok(())
}

fn seed(tx: &mut Tx) -> Res<()> {
    user::explain_groups(
        tx,
        &[
            (USER, "견적을 요청하고 발주하며 공급처 청구서를 넘깁니다."),
            (MANAGER, "승인 한도를 넘는 발주를 승인합니다."),
        ],
    )?;
    tx.seed_once("purchase.admin", admin)
}

fn admin(tx: &mut Tx) -> Res<()> {
    user::give_admin(tx, &[MANAGER])
}

/// One piece of work with the rights of the program. The hooks of other modules see it when all of it is done.
pub(crate) fn work<'a, T, F: FnOnce(&mut Tx<'a>) -> Res<T>>(tx: &mut Tx<'a>, work: F) -> Res<T> {
    tx.together(|tx| tx.sudo(work))
}

/// A mistake of the user, in words for the screen.
pub(crate) fn refuse(text: &str) -> Error {
    Error::Invalid(text.to_string())
}

pub(crate) fn must<T>(value: Option<T>, label: &str) -> Res<T> {
    value.ok_or_else(|| Error::Invalid(format!("'{label}'을(를) 정하십시오.")))
}

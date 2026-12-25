//! A small company that sells office and packing supplies, to try the program out. Everything in it is made up: no tax
//! office has the number 000, no telephone the exchange 0000, and nobody can register a name below `.example`.
//!
//! The demos of later modules find these records with `partner`, `product` and `user`.

mod office;
mod partners;
mod prices;
mod products;

use mbase::{Error, Res};
use mkernel::*;

/// Fills a new installation once. A second call changes nothing, and unlike seeds the records can be deleted.
pub fn load(tx: &mut Tx) -> Res<()> {
    tx.seed_once("base.demo", build)
}

fn build(tx: &mut Tx) -> Res<()> {
    office::build(tx)?;
    partners::build(tx)?;
    products::build(tx)?;
    prices::build(tx)
}

/// A partner by its code, such as `DC01` for the first customer or `DV01` for the first vendor.
pub fn partner(tx: &mut Tx, code: &str) -> Res<i64> {
    by_code(tx, crate::partner::MODEL, "code", code)
}

/// A product by its code, such as `PAP-A4-80`.
pub fn product(tx: &mut Tx, code: &str) -> Res<i64> {
    by_code(tx, crate::product::MODEL, "code", code)
}

/// `sales`, `purchase`, `stock` or `account`.
pub fn user(tx: &mut Tx, login: &str) -> Res<i64> {
    by_code(tx, crate::user::MODEL, "login", login)
}

fn by_code(tx: &mut Tx, model: &str, name: &str, code: &str) -> Res<i64> {
    let found = tx.find(model, field(name).eq(code))?;
    found.ok_or_else(|| Error::Bug(format!("the demo has no {model} {code}")))
}

//! The last eight weeks of the company in the demo of `app_base`: invoices with what was paid of them, bills, rent and
//! wages. The items are services and agreed sums without products, so that the stock has nothing to do with them.

mod general;
mod purchases;
mod sales;

use crate::entry::{self, Kind};
use crate::{READER, USER, invoice};
use app_base::{demo, user};
use mbase::{Date, Dec, Res};
use mkernel::*;

/// Fills a new installation once, after the demo of `app_base`.
pub fn load(tx: &mut Tx) -> Res<()> {
    demo::load(tx)?;
    tx.seed_once("account.demo", build)
}

fn build(tx: &mut Tx) -> Res<()> {
    let accountant = demo::user(tx, "account")?;
    user::add_groups(tx, accountant, &[USER])?;
    let director = demo::user(tx, "director")?;
    user::add_groups(tx, director, &[READER])?;
    general::opening(tx)?;
    let partners = general::partners(tx)?;
    sales::build(tx)?;
    purchases::build(tx, &partners)?;
    general::wages(tx)
}

/// So many days ago.
fn ago(tx: &Tx, days: i32) -> Res<Date> {
    tx.today().add_days(days.saturating_neg())
}

fn account_of(tx: &mut Tx, code: &str) -> Res<i64> {
    tx.xid(&format!("account.account/{code}"))
}

fn term(tx: &mut Tx, key: &str) -> Res<i64> {
    tx.xid(&format!("account.term/{key}"))
}

fn item(name: &str, quantity: i32, price: i32) -> Vals {
    vals! { "name" => name, "quantity" => quantity, "unit_price" => Dec::from(price) }
}

/// An invoice or a bill of this day, posted.
fn post(tx: &mut Tx, kind: Kind, vals: Vals, items: Vec<Vals>) -> Res<i64> {
    let id = invoice::create(tx, kind, vals, items)?;
    entry::post(tx, &[id])?;
    Ok(id)
}

fn pay(tx: &mut Tx, id: i64, args: Vals) -> Res<()> {
    tx.run_action(entry::MODEL, "pay", &[id], &args)?;
    Ok(())
}

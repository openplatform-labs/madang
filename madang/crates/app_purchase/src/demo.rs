//! The last eight weeks of buying for the invented company of `app_base::demo`: what came and was paid, what is late,
//! what waits for a bill, and requests that nobody has sent yet.

mod ahead;
mod notes;
mod past;

use crate::{MANAGER, USER, line, must, order};
use app_base::{company, demo, product, user, vendor};
use mbase::{Date, Res};
use mkernel::*;

/// Fills a new installation once, after the demos of the stock and the accounts.
pub fn load(tx: &mut Tx) -> Res<()> {
    app_stock::demo::load(tx)?;
    app_account::demo::load(tx)?;
    tx.seed_once("purchase.demo", build)
}

fn build(tx: &mut Tx) -> Res<()> {
    let buyer = demo::user(tx, "purchase")?;
    user::add_groups(tx, buyer, &[USER])?;
    let director = demo::user(tx, "director")?;
    user::add_groups(tx, director, &[MANAGER])?;
    let own = tx.xid("base.company")?;
    tx.set(company::MODEL, own, "purchase_limit", 2_000_000)?;
    notes::all(tx)?;
    past::build(tx)?;
    ahead::build(tx)
}

/// The working day that is `days` days ago, or the Friday before it.
fn ago(tx: &Tx, days: i32) -> Res<Date> {
    working(tx.today().add_days(days.saturating_neg())?)
}

/// This day, or the Friday before it.
fn working(date: Date) -> Res<Date> {
    let over = i32::try_from(date.weekday().saturating_sub(5)).unwrap_or(0);
    date.add_days(over.saturating_neg())
}

/// Code and quantity, in the unit in which the vendor sells it.
type Goods = &'static [(&'static str, i64)];

/// A draft for the vendor, written down so many days ago.
fn draft(tx: &mut Tx, days: i32, partner: &str, reference: &str, goods: Goods) -> Res<i64> {
    let partner = demo::partner(tx, partner)?;
    let mut lines = Vec::new();
    for (code, quantity) in goods {
        let product = demo::product(tx, code)?;
        let sold = field("partner_id")
            .eq(partner)
            .and(field("template_id").eq(tx.link(product::MODEL, product, "template_id")?));
        let price = must(tx.find(vendor::MODEL, sold)?, "공급처 가격")?;
        let mut vals = vals! { "product_id" => product, "quantity" => *quantity };
        if let Some(unit) = tx.link(vendor::MODEL, price, "unit_id")? {
            vals.put("unit_id", unit);
        }
        lines.push(Cmd::Create(vals));
    }
    let date = ago(tx, days)?;
    let vals = vals! {
        "name" => tx.next_number(order::MODEL, date)?,
        "partner_id" => partner,
        "vendor_ref" => reference,
        "date" => date,
        "user_id" => demo::user(tx, "purchase")?,
        "line_ids" => lines,
    };
    tx.create(order::MODEL, vals)
}

/// The line of the order for this product.
fn line_of(tx: &mut Tx, order: i64, code: &str) -> Res<i64> {
    let product = demo::product(tx, code)?;
    let own = field("order_id")
        .eq(order)
        .and(field("product_id").eq(product));
    must(tx.find(line::MODEL, own)?, "발주 품목")
}

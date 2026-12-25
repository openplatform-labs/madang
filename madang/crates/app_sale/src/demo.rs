//! The last eight weeks of selling for the invented company of `app_base::demo`. The orders belong to the chances of
//! `app_crm::demo`; what they lack in the warehouse comes in with them.

mod deals;
mod phone;
mod play;
mod story;

use app_base::{partner, product};
use mbase::{Date, Dec, Res};
use mkernel::*;

/// Fills a new installation once, after the demos that this one builds on.
pub fn load(tx: &mut Tx) -> Res<()> {
    app_crm::demo::load(tx)?;
    app_stock::demo::load(tx)?;
    app_account::demo::load(tx)?;
    tx.seed_once("sale.demo", build)
}

fn build(tx: &mut Tx) -> Res<()> {
    diary(tx)?;
    customer_abroad(tx)?;
    phone::all(tx)?;
    play::all(tx)
}

/// Made by a printer when somebody orders some, so it is invoiced with the order and nobody keeps it in stock.
fn diary(tx: &mut Tx) -> Res<()> {
    let office = tx.find(product::CATEGORY, field("name").eq("사무용품"))?;
    let vals = vals! {
        "name" => "맞춤 다이어리 A5",
        "code" => "PAP-DIARY",
        "category_id" => office,
        "list_price" => 36_000,
        "cost" => 21_500,
        "is_stocked" => false,
        "invoice_rule" => "ordered",
        "sale_text" => "표지에 회사 이름을 넣습니다. 시안 확정 뒤 3주 걸립니다.",
    };
    tx.create(product::MODEL, vals)?;
    Ok(())
}

/// Priced in dollars by the list for the country.
fn customer_abroad(tx: &mut Tx) -> Res<()> {
    let vals = vals! {
        "name" => "Papercrane Sample Goods",
        "code" => "DC11",
        "type" => "company",
        "is_customer" => true,
        "country_id" => tx.xid("base.country/US")?,
        "email" => "orders@papercrane.example",
    };
    tx.create(partner::MODEL, vals)?;
    Ok(())
}

/// The working day that was `days` days ago.
fn ago(tx: &Tx, days: i32) -> Res<Date> {
    working(tx.today().add_days(days.saturating_neg())?)
}

/// This day, or the Friday before it.
fn working(date: Date) -> Res<Date> {
    let over = i32::try_from(date.weekday().saturating_sub(5)).unwrap_or(0);
    date.add_days(over.saturating_neg())
}

fn whole(number: i64) -> Res<Dec> {
    Dec::from_int(number)
}

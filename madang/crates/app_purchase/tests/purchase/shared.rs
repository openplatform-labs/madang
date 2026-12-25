//! Small helpers that the tests of `app_valuation` use too.

use app_stock::complete::{self, Entry, Rest};
use mbase::{Date, Dec, Error, Res};
use mkernel::*;

pub const ORDER: &str = "purchase.order";
pub const LINE: &str = "purchase.order.line";
pub const MOVE: &str = "account.move";
pub const ITEM: &str = "account.move.line";

pub fn dec(text: &str) -> Dec {
    Dec::parse(text).unwrap()
}

pub fn day(text: &str) -> Date {
    Date::parse(text).unwrap()
}

/// The words of an error that the user gets to see.
pub fn refusal<T: std::fmt::Debug>(result: Res<T>) -> String {
    match result {
        Err(Error::Invalid(text)) => text,
        other => format!("not refused: {other:?}"),
    }
}

pub fn vendor(tx: &mut Tx, name: &str) -> Res<i64> {
    tx.create("res.partner", vals! { "name" => name, "type" => "company" })
}

pub fn product(tx: &mut Tx, name: &str, cost: &str) -> Res<i64> {
    let vals = vals! { "name" => name, "cost" => dec(cost) };
    tx.create("product.product", vals)
}

/// What the vendor asks for a product, from this quantity on.
pub fn offer(tx: &mut Tx, vendor: i64, product: i64, least: &str, price: &str) -> Res<i64> {
    let vals = vals! {
        "partner_id" => vendor,
        "template_id" => tx.link("product.product", product, "template_id")?,
        "min_quantity" => dec(least),
        "price" => dec(price),
        "delay_days" => 3,
    };
    tx.create("product.supplierinfo", vals)
}

/// So many units of the currency cost this many won from this day on.
pub fn rate(tx: &mut Tx, code: &str, date: &str, value: &str) -> Res<i64> {
    let currency = tx.xid(&format!("base.currency/{code}"))?;
    tx.set("res.currency", currency, "active", true)?;
    let vals = vals! { "currency_id" => currency, "date" => day(date), "value" => dec(value) };
    tx.create("res.currency.rate", vals)?;
    Ok(currency)
}

/// A draft with these products, quantities and prices.
pub fn order(tx: &mut Tx, vendor: i64, goods: &[(i64, &str, &str)]) -> Res<i64> {
    let mut lines = Vec::new();
    for (product, quantity, price) in goods {
        lines.push(Cmd::Create(vals! {
            "product_id" => *product,
            "quantity" => dec(quantity),
            "unit_price" => dec(price),
        }));
    }
    tx.create(ORDER, vals! { "partner_id" => vendor, "line_ids" => lines })
}

/// The same, ordered today.
pub fn ordered(tx: &mut Tx, vendor: i64, goods: &[(i64, &str, &str)]) -> Res<i64> {
    let order = order(tx, vendor, goods)?;
    confirm(tx, order)?;
    Ok(order)
}

pub fn confirm(tx: &mut Tx, order: i64) -> Res<bool> {
    let today = tx.today();
    app_purchase::order::steps::confirm(tx, order, today)
}

pub fn lines(tx: &mut Tx, order: i64) -> Res<Vec<i64>> {
    tx.links(ORDER, order, "line_ids")
}

/// What is still expected for the order.
pub fn expected(tx: &mut Tx, order: i64) -> Res<Vec<i64>> {
    let open = field("purchase_id")
        .eq(order)
        .and(field("return_of_id").is_empty())
        .and(field("state").not_in(["done", "cancelled"]));
    tx.search("stock.transfer", open)
}

/// So much of each product of the next receipt has come. The rest is expected later.
pub fn receive(tx: &mut Tx, order: i64, quantities: &[&str]) -> Res<i64> {
    let transfer = expected(tx, order)?[0];
    let mut entries = Vec::new();
    let moves = tx.links("stock.transfer", transfer, "move_ids")?;
    for (move_id, quantity) in moves.iter().zip(quantities) {
        entries.push(Entry {
            move_id: *move_id,
            quantity: dec(quantity),
            lots: Vec::new(),
        });
    }
    let today = tx.today();
    complete::complete_with(tx, transfer, &entries, Rest::Later, today)?;
    Ok(transfer)
}

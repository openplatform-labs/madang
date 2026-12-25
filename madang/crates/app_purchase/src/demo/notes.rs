//! The warehouse of the demo has received goods with the delivery notes of vendors. Here somebody writes down the orders
//! that they came for, so that these goods are billed and paid like all others.

use super::{ago, working};
use crate::bill::{self, What};
use crate::order::{self, steps};
use crate::{line, must, receipt};
use app_account::entry;
use app_account::matching;
use app_base::demo;
use app_stock::{moves, transfer};
use mbase::{Date, Dec, Res};
use mkernel::*;

/// The vendor sends the bill so many days after the goods.
const BILLED_AFTER: i32 = 3;
/// A bill is paid after so many days.
const PAID_AFTER: i32 = 21;
/// What came less than so many days ago hasn't been billed yet.
const FRESH: i32 = 5;

pub(super) fn all(tx: &mut Tx) -> Res<()> {
    let first = field("kind")
        .eq("in")
        .and(field("purchase_id").is_empty())
        .and(field("return_of_id").is_empty())
        .and(field("backorder_of_id").is_empty());
    let notes = Query::new(first).order("date, id");
    for transfer in tx.page(transfer::MODEL, &notes)? {
        tx.attempt(|tx| write_down(tx, transfer))?;
    }
    Ok(())
}

fn write_down(tx: &mut Tx, first: i64) -> Res<()> {
    let mut transfers = vec![first];
    let mut last = first;
    while let Some(rest) = tx.find(transfer::MODEL, field("backorder_of_id").eq(last))? {
        transfers.push(rest);
        last = rest;
    }
    let order = take(tx, first, &transfers)?;
    let Some(came) = tx.date(transfer::MODEL, last, "done_date")? else {
        return Ok(());
    };
    if came > ago(tx, FRESH)? {
        return Ok(());
    }
    let billed = working(came.add_days(BILLED_AFTER)?)?.max(came);
    let note = tx.text(order::MODEL, order, "vendor_ref")?;
    let number = note.rsplit(' ').next().unwrap_or_default();
    let bill = post(tx, order, billed, number)?;
    returned(tx, order, &transfers, bill)?;
    let paid = working(billed.add_days(PAID_AFTER)?)?;
    if paid <= tx.today() {
        tx.run_action(entry::MODEL, "pay", &[bill], &vals! { "date" => paid })?;
    }
    Ok(())
}

/// The order for these receipts, given shortly before the first of them was planned.
fn take(tx: &mut Tx, first: i64, transfers: &[i64]) -> Res<i64> {
    let planned = must(tx.date(transfer::MODEL, first, "date")?, "예정일")?;
    let date = working(planned.min(tx.today()).add_days(-2)?)?;
    let own = field("transfer_id").is_in(transfers.to_vec());
    let moves = tx.search(moves::MODEL, own)?;
    let mut lines = Vec::new();
    let mut products = Vec::new();
    for own in &moves {
        let product = must(tx.link(moves::MODEL, *own, "product_id")?, "상품")?;
        if products.contains(&product) {
            continue;
        }
        products.push(product);
        lines.push(Cmd::Create(vals! {
            "product_id" => product,
            "quantity" => quantity_of(tx, &moves, product)?,
            "unit_id" => tx.link(moves::MODEL, *own, "product_unit_id")?,
            "discount" => 0,
        }));
    }
    let name = tx.next_number(order::MODEL, date)?;
    let vals = vals! {
        "name" => name.as_str(),
        "partner_id" => tx.link(transfer::MODEL, first, "partner_id")?,
        "vendor_ref" => tx.text(transfer::MODEL, first, "origin")?,
        "date" => date,
        "due" => planned,
        "user_id" => demo::user(tx, "purchase")?,
        "line_ids" => lines,
    };
    let order = tx.create(order::MODEL, vals)?;
    let rate = tx.dec(order::MODEL, order, "rate")?;
    for own in &moves {
        let product = tx.link(moves::MODEL, *own, "product_id")?;
        let like = field("order_id")
            .eq(order)
            .and(field("product_id").eq(product));
        let line = must(tx.find(line::MODEL, like)?, "발주 품목")?;
        let cost = tx.dec(moves::MODEL, *own, "unit_cost")?;
        let price = cost.div(rate)?.round_digits(2)?;
        tx.set(line::MODEL, line, "unit_price", price)?;
        tx.set(moves::MODEL, *own, receipt::LINK, line)?;
    }
    let vals = vals! { "purchase_id" => order, "origin" => name };
    tx.write(transfer::MODEL, transfers, vals)?;
    steps::approve(tx, order, date)?;
    let lines = order::lines_of(tx, order)?;
    receipt::reprice(tx, &lines)?;
    Ok(order)
}

fn quantity_of(tx: &mut Tx, moves: &[i64], product: i64) -> Res<Dec> {
    let mut sum = Dec::ZERO;
    for own in moves {
        if tx.link(moves::MODEL, *own, "product_id")? == Some(product) {
            let is_done = tx.text(moves::MODEL, *own, "state")? == "done";
            let name = if is_done { "done" } else { "needed" };
            sum = sum.add(tx.dec(moves::MODEL, *own, name)?)?;
        }
    }
    Ok(sum)
}

/// A bill, or a refund, for what is owed now.
fn post(tx: &mut Tx, order: i64, date: Date, reference: &str) -> Res<i64> {
    let made = bill::create(tx, &[order], What::Owed, Some(date), reference)?;
    let made = must(made.first().copied(), "청구서")?;
    entry::post(tx, &[made])?;
    Ok(made)
}

/// What went back to the vendor belongs to the order too. The refund is taken off the bill.
fn returned(tx: &mut Tx, order: i64, transfers: &[i64], bill: i64) -> Res<()> {
    let back = field("return_of_id").is_in(transfers.to_vec());
    for transfer in tx.search(transfer::MODEL, back)? {
        for own in tx.links(transfer::MODEL, transfer, "move_ids")? {
            let line = tx.link(moves::MODEL, own, "return_of_id.purchase_line_id")?;
            tx.set(moves::MODEL, own, receipt::LINK, line)?;
        }
        let name = tx.text(order::MODEL, order, "name")?;
        let vals = vals! { "purchase_id" => order, "origin" => name };
        tx.write(transfer::MODEL, &[transfer], vals)?;
        let date = must(tx.date(transfer::MODEL, transfer, "done_date")?, "완료일")?;
        let refund = post(tx, order, date, "반품")?;
        let owed = field("move_id")
            .is_in(vec![bill, refund])
            .and(field("kind").eq("due"));
        let owed = tx.search(entry::LINE, owed)?;
        matching::settle(tx, &owed)?;
    }
    Ok(())
}

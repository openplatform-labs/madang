//! The warehouse of the demo has sent goods to customers who had called or came by. Here somebody writes down what they
//! wanted, so that these goods have an order and are paid for like all others.

use super::play::invoice;
use super::{ago, working};
use crate::{delivery, line, must, order};
use app_account::entry;
use app_base::demo;
use app_stock::{moves, transfer};
use mbase::{Dec, Res};
use mkernel::*;
use std::collections::BTreeMap;

/// What went less than so many days ago isn't invoiced yet.
const INVOICED_AFTER: i32 = 5;
/// What was invoiced less than so many days ago isn't paid yet.
const PAID_AFTER: i32 = 24;

pub(super) fn all(tx: &mut Tx) -> Res<()> {
    let first = field("kind")
        .eq("out")
        .and(field(delivery::ORDER).is_empty())
        .and(field("return_of_id").is_empty())
        .and(field("backorder_of_id").is_empty());
    let calls = Query::new(first).order("date, id");
    for transfer in tx.page(transfer::MODEL, &calls)? {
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
    if tx.text(order::MODEL, order, "delivery_state")? != "full" {
        return Ok(());
    }
    let gone = must(tx.date(transfer::MODEL, last, "done_date")?, "완료일")?;
    if gone > ago(tx, INVOICED_AFTER)? {
        return Ok(());
    }
    let bill = invoice(tx, order, gone)?;
    returned(tx, order, &transfers)?;
    if gone < ago(tx, PAID_AFTER)? {
        let date = working(gone.add_days(PAID_AFTER)?)?;
        tx.run_action(entry::MODEL, "pay", &[bill], &vals! { "date" => date })?;
    }
    Ok(())
}

/// The order for these deliveries, given on the day before the first of them was planned.
fn take(tx: &mut Tx, first: i64, transfers: &[i64]) -> Res<i64> {
    let planned = must(tx.date(transfer::MODEL, first, "date")?, "예정일")?;
    let date = working(planned.min(tx.today()).add_days(-1)?)?;
    let partner = must(tx.link(transfer::MODEL, first, "partner_id")?, "고객")?;
    let mut goods: BTreeMap<i64, (Dec, Vec<i64>)> = BTreeMap::new();
    for own in tx.search(moves::MODEL, field("transfer_id").is_in(transfers.to_vec()))? {
        let product = must(tx.link(moves::MODEL, own, "product_id")?, "상품")?;
        let is_done = tx.text(moves::MODEL, own, "state")? == "done";
        let quantity = tx.dec(moves::MODEL, own, if is_done { "done" } else { "needed" })?;
        let (sum, moves) = goods.entry(product).or_default();
        *sum = sum.add(quantity)?;
        moves.push(own);
    }
    let mut lines = Vec::new();
    for (product, (quantity, _)) in &goods {
        lines.push(Cmd::Create(
            vals! { "product_id" => *product, "quantity" => *quantity },
        ));
    }
    let name = tx.next_number(order::MODEL, date)?;
    let vals = vals! {
        "name" => name.as_str(),
        "partner_id" => partner,
        "date" => date,
        "user_id" => demo::user(tx, "sales")?,
        "line_ids" => lines,
    };
    let order = tx.create(order::MODEL, vals)?;
    for own in order::items(tx, order)? {
        let product = must(tx.link(line::MODEL, own, "product_id")?, "상품")?;
        if let Some((_, moves)) = goods.get(&product) {
            tx.write(moves::MODEL, moves, vals! { delivery::LINE => own })?;
        }
    }
    let vals = vals! { delivery::ORDER => order, "origin" => name };
    tx.write(transfer::MODEL, transfers, vals)?;
    order::confirm_on(tx, order, date)?;
    tx.set(order::MODEL, order, "ship_date", planned)?;
    Ok(order)
}

/// What a customer has brought back belongs to the order too, and is refunded on that day.
fn returned(tx: &mut Tx, order: i64, transfers: &[i64]) -> Res<()> {
    let back = field("return_of_id").is_in(transfers.to_vec());
    for transfer in tx.search(transfer::MODEL, back)? {
        for own in tx.links(transfer::MODEL, transfer, "move_ids")? {
            let line = tx.link(moves::MODEL, own, "return_of_id.sale_line_id")?;
            tx.set(moves::MODEL, own, delivery::LINE, line)?;
        }
        let name = tx.text(order::MODEL, order, "name")?;
        let vals = vals! { delivery::ORDER => order, "origin" => name };
        tx.write(transfer::MODEL, &[transfer], vals)?;
        let date = must(tx.date(transfer::MODEL, transfer, "done_date")?, "완료일")?;
        invoice(tx, order, date)?;
    }
    Ok(())
}

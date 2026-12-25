//! Orders that have gone some way, with what goes wrong on it.

use super::{Goods, ago, draft, line_of};
use crate::bill::{self, What};
use crate::order::{self, steps};
use crate::{must, receipt};
use app_account::entry::{self, LINE};
use app_base::demo;
use app_stock::complete::{self, Rest};
use app_stock::{moves, returns, transfer};
use mbase::{Dec, Error, Res};
use mkernel::*;

pub(super) fn build(tx: &mut Tx) -> Res<()> {
    paper(tx)?;
    machines(tx)?;
    folders(tx)?;
    pens(tx)?;
    tape(tx)?;
    let paper = ordered(tx, 12, "DV01", "", &[("PAP-A4-75", 40)])?;
    come(tx, paper, 1, &[])?;
    boxes(tx)
}

fn ordered(tx: &mut Tx, days: i32, partner: &str, reference: &str, goods: Goods) -> Res<i64> {
    let order = draft(tx, days, partner, reference, goods)?;
    let date = ago(tx, days)?;
    steps::confirm(tx, order, date)?;
    Ok(order)
}

/// Everything that is expected comes, so many days late, but of these goods only so many pieces.
fn come(tx: &mut Tx, order: i64, late: i32, fewer: &[(&str, i64)]) -> Res<i64> {
    let open = field("purchase_id")
        .eq(order)
        .and(field("state").not_in(["done", "cancelled"]));
    let transfer = must(tx.find(transfer::MODEL, open)?, "입고")?;
    let mut entries = complete::planned(tx, transfer)?;
    for (code, quantity) in fewer {
        let product = demo::product(tx, code)?;
        for entry in &mut entries {
            if tx.link(moves::MODEL, entry.move_id, "product_id")? == Some(product) {
                entry.quantity = Dec::from_int(*quantity)?;
            }
        }
    }
    let expected = tx.date(order::MODEL, order, "expected")?;
    let date = must(expected, "입고 예정일")?.add_days(late)?;
    complete::complete_with(tx, transfer, &entries, Rest::Later, date)?;
    Ok(transfer)
}

fn billed(tx: &mut Tx, order: i64, days: i32, reference: &str) -> Res<i64> {
    let date = ago(tx, days)?;
    let made = bill::create(tx, &[order], What::Owed, Some(date), reference)?;
    must(made.first().copied(), "청구서")
}

fn post(tx: &mut Tx, bill: i64) -> Res<()> {
    entry::post(tx, &[bill])?;
    Ok(())
}

fn pay(tx: &mut Tx, bill: i64, days: i32) -> Res<()> {
    let args = vals! { "date" => ago(tx, days)? };
    tx.run_action(entry::MODEL, "pay", &[bill], &args)?;
    Ok(())
}

/// As it should be.
fn paper(tx: &mut Tx) -> Res<()> {
    let goods = &[("PAP-A4-80", 12), ("PAP-A3-75", 4)];
    let order = ordered(tx, 54, "DV01", "종견-0398", goods)?;
    come(tx, order, 0, &[])?;
    let bill = billed(tx, order, 51, "종-3188")?;
    post(tx, bill)?;
    pay(tx, bill, 20)
}

/// From abroad, paid when the yuan had another rate.
fn machines(tx: &mut Tx) -> Res<()> {
    let goods = &[("DEV-LA", 10), ("DEV-PC", 5)];
    let order = ordered(tx, 48, "DV05", "", goods)?;
    come(tx, order, 0, &[])?;
    let bill = billed(tx, order, 25, "HX-20417")?;
    post(tx, bill)?;
    pay(tx, bill, 5)
}

/// The rest came later, and the vendor asks a little more than agreed.
fn folders(tx: &mut Tx) -> Res<()> {
    let goods = &[("FIL-RB", 40), ("FIL-PB", 30), ("PEN-WB", 5)];
    let order = ordered(tx, 40, "DV02", "", goods)?;
    come(tx, order, 0, &[("FIL-RB", 25)])?;
    come(tx, order, 4, &[])?;
    let bill = billed(tx, order, 34, "반-0098")?;
    let line = line_of(tx, order, "FIL-RB")?;
    let own = field("item_of").eq(bill).and(field(bill::LINK).eq(line));
    let item = must(tx.find(LINE, own)?, "품목")?;
    tx.set(LINE, item, "unit_price", 3_000)?;
    post(tx, bill)?;
    pay(tx, bill, 10)
}

/// Not paid yet.
fn pens(tx: &mut Tx) -> Res<()> {
    let order = ordered(tx, 30, "DV06", "", &[("PEN-GEL-BK-05", 20)])?;
    come(tx, order, 0, &[])?;
    let bill = billed(tx, order, 14, "INV-A1160")?;
    post(tx, bill)
}

/// Some rolls of string were torn and went back after they had been billed. The vendor owes us a refund.
fn tape(tx: &mut Tx) -> Res<()> {
    let goods = &[("PCK-TP-C", 3), ("PCK-KP", 40)];
    let order = ordered(tx, 24, "DV03", "", goods)?;
    let transfer = come(tx, order, 0, &[])?;
    let bill = billed(tx, order, 20, "모의-2402")?;
    post(tx, bill)?;
    let line = line_of(tx, order, "PCK-KP")?;
    let own = field(receipt::LINK).eq(line);
    let came = must(tx.find(moves::MODEL, own)?, "입고 품목")?;
    let date = ago(tx, 18)?;
    let back = returns::create_for(tx, transfer, &[(came, Dec::from_int(5)?)], date)?;
    complete::complete(tx, back, date)
}

/// The small ones should have been here days ago.
fn boxes(tx: &mut Tx) -> Res<()> {
    let goods = &[("PCK-BX-S", 12), ("PCK-BX-M", 6)];
    let order = ordered(tx, 9, "DV03", "모견-771", goods)?;
    let came = come(tx, order, 0, &[("PCK-BX-S", 0)])?;
    if tx.text(transfer::MODEL, came, "state")? != "done" {
        return Err(Error::Bug("the first boxes have not come".to_string()));
    }
    Ok(())
}

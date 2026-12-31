//! What always holds between orders, receipts, bills and the ledger.

use crate::shared::*;
use app_stock::check;
use mbase::{Dec, Error, Res};
use mkernel::*;

fn broken<T>(words: String) -> Res<T> {
    Err(Error::Bug(words))
}

fn sum(tx: &mut Tx, model: &str, domain: Domain, name: &str) -> Res<Dec> {
    let found = tx.search(model, domain)?;
    tx.sum(model, &found, name)
}

/// The balance of the clearing account that belongs to a line of an order: what was billed and settled, less what came.
pub fn clearing(tx: &mut Tx, line: i64) -> Res<Dec> {
    let own = field("purchase_line_id")
        .eq(line)
        .and(field("clears_receipt").eq(true))
        .and(field("state").eq("posted"));
    let billed = sum(tx, ITEM, own, "balance")?;
    let own = field("gap_line_id")
        .eq(line)
        .and(field("state").eq("posted"));
    let settled = sum(tx, ITEM, own, "balance")?;
    let own = field("move_id.purchase_line_id").eq(line);
    let came = sum(tx, "stock.value", own, "amount")?;
    billed.add(settled)?.sub(came)
}

/// What the record comes to before taxes.
fn price(tx: &mut Tx, model: &str, id: i64) -> Res<Dec> {
    let kept = Dec::from(100).sub(tx.dec(model, id, "discount")?)?;
    let price = tx.dec(model, id, "unit_price")?;
    let price = price
        .mul(tx.dec(model, id, "quantity")?)?
        .mul_div(kept, Dec::from(100))?;
    let step = tx.dec(model, id, "currency_id.rounding")?;
    price.round_step(step, mbase::Round::HalfUp)
}

/// What is billed and what is open are always the whole, whatever the bills say as a quantity.
fn check_amount(tx: &mut Tx, line: i64, is_confirmed: bool, name: &str) -> Res<()> {
    let mut billed = Dec::ZERO;
    let live = field("purchase_line_id")
        .eq(line)
        .and(field("state").ne("cancelled"));
    for item in tx.search(ITEM, live)? {
        let part = price(tx, ITEM, item)?;
        billed = if tx.text(ITEM, item, "move_kind")? == "purchase_refund" {
            billed.sub(part)?
        } else {
            billed.add(part)?
        };
    }
    let told = tx.dec(LINE, line, "billed_amount")?;
    let open = tx.dec(LINE, line, "open_amount")?;
    let whole = price(tx, LINE, line)?;
    if told != billed || (is_confirmed && told.add(open)? != whole) {
        return broken(format!(
            "{name}: {told} billed and {open} open, not {billed} of {whole}"
        ));
    }
    Ok(())
}

/// Looks at every line of every order.
pub fn holds(tx: &mut Tx) -> Res<()> {
    check::invariants(tx)?;
    for line in tx.search(LINE, field("kind").eq("item"))? {
        let name = format!("line {line} ({})", tx.label(LINE, line)?);
        let own = field("purchase_line_id")
            .eq(line)
            .and(field("state").eq("done"));
        let came = own.clone().and(field("source_id.kind").eq("supplier"));
        let back = own.and(field("target_id.kind").eq("supplier"));
        let came = sum(tx, "stock.move", came, "done")?;
        let received = came.sub(sum(tx, "stock.move", back, "done")?)?;
        let is_goods = tx.text(LINE, line, "product_id.type")? == "goods";
        let is_confirmed = tx.text(LINE, line, "state")? == "confirmed";
        if tx.text(LINE, line, "basis")? == "amount" {
            check_amount(tx, line, is_confirmed, &name)?;
        }
        // Drafts of bills count as billed but aren't in the ledger yet.
        let drafts = field("purchase_line_id")
            .eq(line)
            .and(field("state").eq("draft"));
        if !is_goods || !is_confirmed || tx.count(ITEM, drafts)? > 0 {
            continue;
        }
        let basis = if tx.text(LINE, line, "basis")? == "received" {
            received
        } else {
            tx.dec(LINE, line, "needed")?
        };
        let billed = basis.sub(tx.dec(LINE, line, "owed")?)?;
        let clearing = clearing(tx, line)?;
        if billed == received && !clearing.is_zero() {
            return broken(format!("{name} came and is billed, but {clearing} is left"));
        }
    }
    let unbalanced = field("state").eq("posted");
    for group in tx.group(ITEM, unbalanced, &["move_id"], &["balance"])? {
        if group.sums.first().is_some_and(|sum| !sum.is_zero()) {
            return broken(format!("entry {:?} doesn't balance", group.keys));
        }
    }
    Ok(())
}

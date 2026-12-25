//! Whether everything that orders say about themselves is true. For tests: it looks at every order and counts anew from
//! the deliveries and the invoices.

use crate::order::{self, CONFIRMED};
use crate::{billing, delivery, line};
use app_account::entry;
use app_base::unit;
use app_stock::moves;
use mbase::{Dec, Error, Res, Round};
use mkernel::*;
use std::collections::BTreeMap;

/// Checks all orders of the database. The error names the order and what is wrong with it.
pub fn invariants(tx: &mut Tx) -> Res<()> {
    tx.sudo(|tx| {
        for order in tx.search(order::MODEL, Domain::All)? {
            for id in order::items(tx, order)? {
                check_delivery(tx, order, id)?;
                check_invoicing(tx, order, id)?;
            }
            let off = gap(tx, order)?;
            let slack = billing::slack(tx, order, 0)?;
            if off.abs()? > slack {
                return wrong(tx, order, &format!("its invoices are {off} off"));
            }
        }
        Ok(())
    })
}

/// By how much the invoices of an order come to more than the invoiced quantities and the open down payments. Nothing
/// as long as nobody has changed an invoice by hand.
pub fn gap(tx: &mut Tx, order: i64) -> Res<Dec> {
    let mut quantities = BTreeMap::new();
    for id in order::items(tx, order)? {
        quantities.insert(id, tx.dec(line::MODEL, id, "invoiced")?);
    }
    let (mut invoiced, mut advances) = (Dec::ZERO, Dec::ZERO);
    for item in tx.search(entry::LINE, field("sale_order_id").eq(order))? {
        invoiced = invoiced.add(billing::signed(tx, item, "total")?)?;
        advances = advances.add(billing::signed(tx, item, "sale_deposit_amount")?)?;
    }
    invoiced
        .sub(order::value_of(tx, order, &quantities)?)?
        .sub(advances)
}

fn check_delivery(tx: &mut Tx, order: i64, id: i64) -> Res<()> {
    let is_order = tx.text(order::MODEL, order, "state")? == CONFIRMED;
    let (Some(own), Some(other)) = (
        tx.link(line::MODEL, id, "unit_id")?,
        tx.link(line::MODEL, id, "product_id.unit_id")?,
    ) else {
        return wrong(tx, order, "a line has no unit");
    };
    if !tx.flag(line::MODEL, id, "is_goods")? {
        let live = field(delivery::LINE)
            .eq(id)
            .and(field("state").ne("cancelled"));
        if tx.count(moves::MODEL, live)? > 0 {
            return wrong(tx, order, "a service is on a transfer");
        }
        return Ok(());
    }
    let quantity = tx.dec(line::MODEL, id, "quantity")?;
    let wanted = unit::convert(tx, quantity, own, other, Round::HalfUp)?;
    let (mut sent, mut back, mut planned) = (Dec::ZERO, Dec::ZERO, Dec::ZERO);
    for one in tx.search(moves::MODEL, field(delivery::LINE).eq(id))? {
        let is_back = tx.link(moves::MODEL, one, "return_of_id")?.is_some();
        let is_again = is_back && tx.text(moves::MODEL, one, "target_id.kind")? == "customer";
        match (tx.text(moves::MODEL, one, "state")?.as_str(), is_back) {
            ("cancelled", _) => {}
            ("done", true) if is_again => back = back.sub(tx.dec(moves::MODEL, one, "done")?)?,
            ("done", true) => back = back.add(tx.dec(moves::MODEL, one, "done")?)?,
            ("done", false) => sent = sent.add(tx.dec(moves::MODEL, one, "done")?)?,
            (_, true) => {}
            _ => planned = planned.add(tx.dec(moves::MODEL, one, "needed")?)?,
        }
    }
    if planned.is_positive() && !is_order {
        return wrong(tx, order, "goods are planned for what is no order");
    }
    if planned > wanted.sub(sent)?.max(Dec::ZERO) {
        return wrong(tx, order, "goods are planned twice");
    }
    let is_missing = is_order && sent.add(planned)? < wanted;
    let missing = tx.dec(line::MODEL, id, "missing")?;
    if is_missing != missing.is_positive() {
        let what = format!("{missing} are missing of {wanted}, {sent} went, {planned} are planned");
        return wrong(tx, order, &what);
    }
    let kept = line::in_unit(tx, sent.sub(back)?, other, own, Round::HalfUp)?;
    let told = tx.dec(line::MODEL, id, "delivered")?;
    if kept != told && sent.sub(back)? != wanted {
        return wrong(tx, order, &format!("{told} are delivered, not {kept}"));
    }
    Ok(())
}

fn check_invoicing(tx: &mut Tx, order: i64, id: i64) -> Res<()> {
    let mut counted = Dec::ZERO;
    for item in tx.search(entry::LINE, field("sale_line_id").eq(id))? {
        if tx.link(entry::LINE, item, "sale_order_id")? != Some(order) {
            return wrong(tx, order, "an invoice item belongs to another order");
        }
        counted = counted.add(billing::quantity_of(tx, item, id)?)?;
    }
    let told = tx.dec(line::MODEL, id, "invoiced")?;
    if counted != told {
        return wrong(tx, order, &format!("{told} are invoiced, not {counted}"));
    }
    Ok(())
}

fn wrong<T>(tx: &mut Tx, order: i64, what: &str) -> Res<T> {
    let name = tx.text(order::MODEL, order, "name")?;
    Err(Error::Bug(format!("{name}: {what}")))
}

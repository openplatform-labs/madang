//! What arrives for an order. `app_stock` keeps the receipts; this tells it what is wanted, when and at what cost.

use crate::{USER, line, must, order, work};
use app_stock::transfer::{self, Kind};
use app_stock::{moves, plan, reorder, warehouse};
use mbase::{Dec, Res};
use mkernel::*;

/// The field of `stock.move` that names the line of the order.
pub const LINK: &str = "purchase_line_id";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(moves::MODEL)
        .field(
            LINK,
            many2one("발주 품목", line::MODEL)
                .on_delete_restrict()
                .readonly()
                .carried(),
        )
        .permit(USER, "r", field("transfer_id").allows(Access::Read))
        .done()?;
    b.extend(transfer::MODEL)
        .field(
            "purchase_id",
            many2one("발주", order::MODEL)
                .on_delete_restrict()
                .readonly()
                .carried(),
        )
        .permit(USER, "r", field("purchase_id").is_set())
        .done()?;
    b.extend(line::MODEL)
        .field("move_ids", one2many("입고", moves::MODEL, LINK))
        .done()?;
    b.extend(order::MODEL)
        .field(
            "transfer_ids",
            one2many("입고", transfer::MODEL, "purchase_id"),
        )
        .done()?;
    // Whoever buys chooses the warehouse and sees what is missing there.
    b.extend(warehouse::MODEL)
        .permit(USER, "r", Domain::All)
        .done()?;
    b.extend(reorder::MODEL)
        .permit(USER, "r", Domain::All)
        .done()
}

/// What one of the product costs us as ordered: after the discount, without tax, in the currency of the company and for
/// the unit in which the product is counted.
pub fn unit_cost(tx: &mut Tx, line: i64) -> Res<Dec> {
    tx.sudo(|tx| {
        let rate = tx.dec(line::MODEL, line, "order_id.rate")?;
        line::net_price(tx, line)?.mul(rate)
    })
}

/// Expects for these lines of a confirmed order what they want in all. What is new joins the receipt of the lines that are
/// still to come.
pub(crate) fn cover(tx: &mut Tx, order: i64, lines: &[i64]) -> Res<()> {
    let mut wants = Vec::new();
    let others = coming(tx, order, lines)?;
    for line in lines.iter().chain(&others) {
        if !line::is_goods(tx, *line)? {
            continue;
        }
        let set = vals! { LINK => *line, "unit_cost" => unit_cost(tx, *line)? };
        wants.push(plan::Want {
            product: must(tx.link(line::MODEL, *line, "product_id")?, "상품")?,
            quantity: tx.dec(line::MODEL, *line, "quantity")?,
            unit: must(tx.link(line::MODEL, *line, "unit_id")?, "단위")?,
            set,
        });
    }
    if wants.is_empty() {
        return Ok(());
    }
    let today = tx.today();
    let plan = plan::Plan {
        kind: Kind::In,
        warehouse: must(tx.link(order::MODEL, order, "warehouse_id")?, "받을 창고")?,
        partner: tx.link(order::MODEL, order, "partner_id")?,
        date: tx.date(order::MODEL, order, "expected")?.unwrap_or(today),
        origin: tx.text(order::MODEL, order, "name")?,
        set: vals! { "purchase_id" => order },
        wants,
    };
    plan::cover(tx, &plan, LINK)?;
    Ok(())
}

/// The other lines of the order that are still expected.
fn coming(tx: &mut Tx, order: i64, lines: &[i64]) -> Res<Vec<i64>> {
    let others = field("order_id")
        .eq(order)
        .and(field("id").not_in(lines.to_vec()))
        .and(field("move_ids").any(unfinished()));
    tx.sudo(|tx| tx.search(line::MODEL, others))
}

pub(crate) fn cancel_open(tx: &mut Tx, lines: &[i64]) -> Res<()> {
    plan::cancel_open(tx, LINK, lines)
}

fn unfinished() -> Domain {
    field("state")
        .not_in(["done", "cancelled"])
        .and(field("return_of_id").is_empty())
}

/// What is still to come has the new price.
pub(crate) fn reprice(tx: &mut Tx, lines: &[i64]) -> Res<()> {
    work(tx, |tx| {
        for line in lines {
            let open = tx.search(moves::MODEL, unfinished().and(field(LINK).eq(*line)))?;
            if !open.is_empty() {
                let cost = unit_cost(tx, *line)?;
                tx.write(moves::MODEL, &open, vals! { "unit_cost" => cost })?;
            }
        }
        Ok(())
    })
}

/// What is still to come is expected on the day that the order says now.
pub(crate) fn reschedule(tx: &mut Tx, order: i64) -> Res<()> {
    work(tx, |tx| {
        let Some(date) = tx.date(order::MODEL, order, "expected")? else {
            return Ok(());
        };
        let open = unfinished().and(field("purchase_id").eq(order));
        for id in tx.search(transfer::MODEL, open)? {
            if tx.date(transfer::MODEL, id, "date")? != Some(date) {
                tx.set(transfer::MODEL, id, "date", date)?;
            }
        }
        Ok(())
    })
}

//! The goods of an order on their way: `app_stock` moves them, the order only says what it wants.

mod screens;

pub(crate) use screens::screens;

use crate::{line, must, order};
use app_base::product;
use app_crm::OWN;
use app_stock::transfer::{self, Kind};
use app_stock::{moves, plan, warehouse};
use mbase::{Dec, Res};
use mkernel::*;
use std::collections::BTreeMap;

/// The field of `stock.move` that names the line of the order. Backorders and returns have it too.
pub const LINE: &str = "sale_line_id";
/// The field of `stock.transfer` that names the order.
pub const ORDER: &str = "sale_id";
/// The field of `stock.transfer` that says what the order says about the goods. Whoever packs them can't see the order.
const WORDING: &str = "sale_wording";
/// The states of a transfer or its lines that are not at their end.
pub(crate) const UNFINISHED: [&str; 4] = ["draft", "waiting", "partial", "ready"];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(moves::MODEL)
        .field(
            LINE,
            many2one("판매 품목", line::MODEL)
                .on_delete_restrict()
                .readonly()
                .carried(),
        )
        .permit(OWN, "r", field("transfer_id").allows(Access::Read))
        .done()?;
    b.extend(transfer::MODEL)
        .field(
            ORDER,
            many2one("판매 주문", order::MODEL)
                .on_delete_restrict()
                .readonly()
                .carried()
                .indexed(),
        )
        .field(
            WORDING,
            multiline("주문 내용")
                .compute(
                    wording,
                    &[
                        "move_ids.sale_line_id.name",
                        "move_ids.sale_line_id.option_ids",
                        "move_ids.product_id",
                    ],
                )
                .reads(&[product::MODEL, product::TEMPLATE, product::OPTION])
                .stored()
                .help("주문에서 고른 옵션과 적은 설명입니다. 포장하고 인쇄할 때 봅니다."),
        )
        .permit(OWN, "r", field(ORDER).allows(Access::Read))
        .done()?;
    b.extend("stock.move.line")
        .permit(OWN, "r", field("move_id").allows(Access::Read))
        .done()?;
    // For the choice of a warehouse on the order.
    b.extend(warehouse::MODEL)
        .permit(OWN, "r", Domain::All)
        .done()?;
    line::links(b)?;
    b.extend(order::MODEL)
        .field(
            "transfer_ids",
            one2many("출고와 반품", transfer::MODEL, ORDER),
        )
        .done()
}

fn wording(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut words = Vec::new();
        for own in tx.links(transfer::MODEL, *id, "move_ids")? {
            let Some(line) = tx.link(moves::MODEL, own, LINE)? else {
                continue;
            };
            let text = line::wording(tx, line)?;
            if !text.is_empty() {
                let product = tx.text(moves::MODEL, own, "product_id.full_name")?;
                words.push(format!("{product}: {text}"));
            }
        }
        tx.assign(transfer::MODEL, *id, WORDING, words.join("\n"))?;
    }
    Ok(())
}

/// Brings the deliveries to what all lines of the order want.
pub(crate) fn cover_all(tx: &mut Tx, order: i64) -> Res<()> {
    let lines = order::items(tx, order)?;
    cover(tx, &lines)
}

/// The same for some lines of running orders. However often it is called, nothing is planned twice.
pub(crate) fn cover(tx: &mut Tx, lines: &[i64]) -> Res<()> {
    let mut by_order: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    for id in lines {
        if tx.flag(line::MODEL, *id, "is_goods")? {
            let order = must(tx.link(line::MODEL, *id, "order_id")?, "주문")?;
            by_order.entry(order).or_default().push(*id);
        }
    }
    for (order, lines) in by_order {
        cover_order(tx, order, &lines)?;
    }
    Ok(())
}

fn cover_order(tx: &mut Tx, order: i64, lines: &[i64]) -> Res<()> {
    let mut wants = Vec::new();
    for id in lines {
        let quantity = tx.dec(line::MODEL, *id, "quantity")?;
        let delivered = tx.dec(line::MODEL, *id, "delivered")?;
        wants.push(plan::Want {
            product: must(tx.link(line::MODEL, *id, "product_id")?, "상품")?,
            // More than was ordered may have gone out, which must not be refused here.
            quantity: quantity.max(delivered),
            unit: must(tx.link(line::MODEL, *id, "unit_id")?, "단위")?,
            set: vals! { LINE => *id, "sequence" => tx.int(line::MODEL, *id, "sequence")? },
        });
    }
    let others = items_without(tx, order, lines)?;
    for id in others {
        wants.extend(as_it_is(tx, id)?);
    }
    let today = tx.today();
    let planned = tx.date(order::MODEL, order, "ship_date")?;
    let plan = plan::Plan {
        kind: Kind::Out,
        warehouse: must(tx.link(order::MODEL, order, "warehouse_id")?, "창고")?,
        partner: tx.link(order::MODEL, order, "delivery_partner_id")?,
        date: planned.unwrap_or(today).max(today),
        origin: tx.text(order::MODEL, order, "name")?,
        set: vals! { ORDER => order },
        wants,
    };
    plan::cover(tx, &plan, LINE)?;
    Ok(())
}

fn items_without(tx: &mut Tx, order: i64, lines: &[i64]) -> Res<Vec<i64>> {
    let mut others = order::items(tx, order)?;
    others.retain(|id| !lines.contains(id));
    Ok(others)
}

/// Wants of a line what is planned for it anyway. Nothing changes about it, but new goods can go with the same delivery.
fn as_it_is(tx: &mut Tx, line: i64) -> Res<Option<plan::Want>> {
    let own = field(LINE)
        .eq(line)
        .and(field("return_of_id").is_empty())
        .and(field("state").ne("cancelled"));
    let (mut quantity, mut is_open) = (Dec::ZERO, false);
    for id in tx.search(moves::MODEL, own)? {
        let is_done = tx.text(moves::MODEL, id, "state")? == "done";
        is_open |= !is_done;
        let name = if is_done { "done" } else { "needed" };
        quantity = quantity.add(tx.dec(moves::MODEL, id, name)?)?;
    }
    if !is_open {
        return Ok(None);
    }
    let product = must(tx.link(line::MODEL, line, "product_id")?, "상품")?;
    Ok(Some(plan::Want {
        product,
        quantity,
        unit: must(tx.link(product::MODEL, product, "unit_id")?, "단위")?,
        set: vals! { LINE => line },
    }))
}

/// Nothing more goes out for these lines.
pub(crate) fn cancel_open(tx: &mut Tx, lines: &[i64]) -> Res<()> {
    if lines.is_empty() {
        return Ok(());
    }
    plan::cancel_open(tx, LINE, lines)
}

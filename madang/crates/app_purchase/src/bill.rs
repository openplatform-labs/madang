//! The bills of vendors for what was ordered. `app_account` keeps them; this drafts them from orders, says where a bill
//! differs from its order, and counts what is billed.

mod compare;
mod create;
mod take;

pub use create::{What, create};
pub(crate) use create::{bill_action, prefill};
pub(crate) use take::rows as take_rows;

use crate::{USER, line, order, refuse, work};
use app_account::entry::{self, LINE};
use mbase::{Dec, Res};
use mkernel::*;

/// The field of an item of a bill that names the line of the order.
pub const LINK: &str = "purchase_line_id";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(LINE)
        .field(
            LINK,
            many2one("발주 품목", line::MODEL)
                .on_delete_restrict()
                .readonly()
                .carried(),
        )
        .on_change(&[LINK], keep_link)
        .constraint(
            &[LINK, "currency_id", "purchase_line_id.basis"],
            line::check_currency,
        )
        .permit(USER, "r", field("move_id").allows(Access::Read))
        .done()?;
    b.extend(line::MODEL)
        .field("bill_item_ids", one2many("청구서 품목", LINE, LINK))
        .done()?;
    b.extend(entry::MODEL)
        .field(
            "purchase_gaps",
            multiline("발주와 다른 점")
                .compute(
                    compare::gaps,
                    &[
                        "kind",
                        "item_ids.quantity",
                        "item_ids.unit_id",
                        "item_ids.unit_price",
                        "item_ids.discount",
                        "item_ids.purchase_line_id.unit_price",
                        "item_ids.purchase_line_id.discount",
                        "item_ids.purchase_line_id.billed",
                        "item_ids.purchase_line_id.received",
                        "item_ids.purchase_line_id.quantity",
                        "item_ids.purchase_line_id.basis",
                        "item_ids.purchase_line_id.open_amount",
                    ],
                )
                .reads(compare::READS),
        )
        .field(
            "purchase_id",
            many2one("발주", order::MODEL)
                .compute(first_order, &["item_ids.purchase_line_id"])
                .reads(&["item_ids.purchase_line_id.order_id"])
                .groups(&[USER, app_account::READER]),
        )
        .action(
            Action::new("take_orders", "발주 품목 가져오기", take::run)
                .visible_when(
                    field("kind")
                        .eq("purchase_bill")
                        .and(field("state").eq("draft"))
                        .and(field("partner_id").is_set()),
                )
                .groups(&[app_account::USER])
                .sudo(),
        )
        .permit(USER, "r", has_ordered())
        .done()?;
    line::register_progress(b)?;
    order::register_progress(b)
}

/// Bills with at least one line of an order. Asking whether the path is set would also be true without any lines.
pub(crate) fn has_ordered() -> Domain {
    field("item_ids").any(field(LINK).is_set())
}

/// Whose flow a bill shows. One for several orders shows that of the first.
fn first_order(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut found = None;
        for item in tx.links(entry::MODEL, *id, "item_ids")? {
            if tx.link(LINE, item, LINK)?.is_some() {
                found = tx.link(LINE, item, "purchase_line_id.order_id")?;
                break;
            }
        }
        tx.assign(entry::MODEL, *id, "purchase_id", found)?;
    }
    Ok(())
}

/// What is posted was settled with its order.
fn keep_link(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(LINE, *id, "state")? == "posted" && !tx.is_new(LINE, *id)? {
            return Err(refuse("전기한 청구서의 발주 품목은 바꿀 수 없습니다."));
        }
    }
    Ok(())
}

fn items_of(tx: &mut Tx, lines: &[i64]) -> Res<Vec<i64>> {
    let own = field(LINK)
        .is_in(lines.to_vec())
        .and(field("item_of").is_set());
    tx.search(LINE, own)
}

/// How many items of bills there are for these lines, also of cancelled ones.
pub(crate) fn count_of(tx: &mut Tx, lines: &[i64]) -> Res<usize> {
    Ok(items_of(tx, lines)?.len())
}

/// Takes the lines of an order that is given up off the drafts. What is posted has to be refunded first.
pub(crate) fn let_go(tx: &mut Tx, lines: &[i64]) -> Res<()> {
    work(tx, |tx| {
        let mut drafts = Vec::new();
        let mut posted: Vec<(i64, Dec)> = Vec::new();
        for item in items_of(tx, lines)? {
            match tx.text(LINE, item, "item_of.state")?.as_str() {
                "draft" => drafts.push(item),
                "posted" => {
                    let line = tx.link(LINE, item, LINK)?.unwrap_or(0);
                    let unit = tx.link(LINE, item, "product_id.unit_id")?.unwrap_or(0);
                    let quantity = if line::is_by_amount(tx, line)? {
                        line::said(tx, item)?
                    } else {
                        line::billed(tx, item, unit)?
                    };
                    match posted.iter_mut().find(|(own, _)| *own == line) {
                        Some((_, sum)) => *sum = sum.add(quantity)?,
                        None => posted.push((line, quantity)),
                    }
                }
                _ => {}
            }
        }
        if posted.iter().any(|(_, sum)| !sum.is_zero()) {
            return Err(refuse(
                "전기한 청구서가 있는 발주는 취소할 수 없습니다. 먼저 환불하십시오.",
            ));
        }
        let mut bills = Vec::new();
        for item in &drafts {
            bills.extend(tx.link(LINE, *item, "item_of")?);
        }
        tx.delete(LINE, &drafts)?;
        bills.sort_unstable();
        bills.dedup();
        for bill in bills {
            if tx.links(entry::MODEL, bill, "item_ids")?.is_empty() {
                tx.run_action(entry::MODEL, "cancel", &[bill], &Vals::new())?;
            }
        }
        Ok(())
    })
}

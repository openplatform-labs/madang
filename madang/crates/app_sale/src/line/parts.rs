//! Lines that are invoiced by an amount, as work that is paid in parts. What an invoice says as the quantity says nothing
//! there: only what it comes to counts.

use super::{ITEM, MODEL};
use crate::{billing, order, refuse};
use app_account::{entry, tax};
use app_base::currency;
use mbase::{Dec, Res};
use mcalc::tax::{Line, counts_pieces, price_of};
use mkernel::*;
use std::collections::BTreeSet;

pub(crate) const BY_AMOUNT: &str = "amount";

/// Whether the line is invoiced by its amount, as work that is paid in parts. Then `invoiced_amount` says how much is
/// invoiced, and `open_amount` how much can still be.
pub fn is_by_amount(tx: &mut Tx, id: i64) -> Res<bool> {
    Ok(tx.text(MODEL, id, "invoice_rule")? == BY_AMOUNT)
}

/// Whether documents of a later module say how much of the line is due, as the claims of a project do. That module
/// replaces `nobody_claims`. The order invoices nothing of such a line by itself.
pub(crate) const CLAIMED: &str = "is_claimed";

fn nobody_claims(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        tx.assign(MODEL, *id, CLAIMED, false)?;
    }
    Ok(())
}

/// How far a line is invoiced: in quantities, or in money if it is invoiced by its amount.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Got {
    pub invoiced: Dec,
    /// What can be invoiced now. Below zero, it is to be refunded.
    pub open: Dec,
    /// What it will be in the end.
    pub whole: Dec,
}

pub(crate) fn got(tx: &mut Tx, id: i64) -> Res<Got> {
    let (invoiced, open) = if is_by_amount(tx, id)? {
        ("invoiced_amount", "open_amount")
    } else {
        ("invoiced", "to_invoice")
    };
    Ok(Got {
        invoiced: tx.dec(MODEL, id, invoiced)?,
        open: tx.dec(MODEL, id, open)?,
        whole: if is_by_amount(tx, id)? {
            whole(tx, id)?
        } else {
            tx.dec(MODEL, id, "expected")?
        },
    })
}

/// The lines of an order that are left to the claims: those that are claimed and not settled. A claim can't become a
/// refund, so if all of them together are below zero, none is left to it, and the order gives the money back.
pub(crate) fn left_to_claims(tx: &mut Tx, order: i64) -> Res<BTreeSet<i64>> {
    let mut found = BTreeSet::new();
    let mut sum = Dec::ZERO;
    for id in order::items(tx, order)? {
        let open = tx.dec(MODEL, id, "open_amount")?;
        if tx.flag(MODEL, id, CLAIMED)? && !open.is_zero() {
            sum = sum.add(open)?;
            found.insert(id);
        }
    }
    if sum.is_negative() {
        found.clear();
    }
    Ok(found)
}

/// The smallest amount in the currency of the record.
pub(crate) fn step(tx: &mut Tx, model: &str, id: i64) -> Res<Dec> {
    match tx.link(model, id, "currency_id")? {
        Some(currency) => currency::step(tx, currency),
        None => Dec::from_raw(1),
    }
}

fn price(tx: &mut Tx, model: &str, id: i64) -> Res<Dec> {
    let line = Line {
        unit_price: tx.dec(model, id, "unit_price")?,
        quantity: tx.dec(model, id, "quantity")?,
        discount: tx.dec(model, id, "discount")?,
        taxes: Vec::new(),
    };
    let step = step(tx, model, id)?;
    price_of(&line, step)
}

fn whole(tx: &mut Tx, id: i64) -> Res<Dec> {
    price(tx, MODEL, id)
}

/// What an item of an invoice comes to before taxes, as the order sees it.
pub(crate) fn said(tx: &mut Tx, item: i64) -> Res<Dec> {
    let amount = price(tx, entry::LINE, item)?;
    billing::as_seen(tx, item, amount)
}

pub(super) fn register(b: &mut Builder) -> Res<()> {
    let amount = |label: &str| money(label, "currency_id").stored();
    b.extend(MODEL)
        .field(
            CLAIMED,
            boolean("기성으로 청구")
                .stored()
                .help("한 만큼을 차수마다 인정받아 청구하는 품목입니다. 주문에서 바로 송장을 만들지 않습니다."),
        )
        .compute(&[CLAIMED], nobody_claims, &["invoice_rule"])
        .field(
            "invoiced_amount",
            amount("청구한 금액").help(
                "금액으로 청구하는 품목에만 있습니다. 단가처럼 세금을 더하기 전이고, 초안도 셉니다.",
            ),
        )
        .compute_reading(
            &["invoiced_amount"],
            invoiced,
            &[
                "invoice_rule",
                "item_ids.quantity",
                "item_ids.unit_price",
                "item_ids.discount",
                "item_ids.state",
                "item_ids.move_kind",
            ],
            &["item_ids.currency_id", currency::MODEL],
        )
        .constraint(&["invoiced_amount"], keep_refunds_below)
        .field(
            "open_amount",
            amount("청구할 금액")
                .help("금액으로 청구하는 품목에서 아직 송장이 없는 금액입니다. 0보다 작으면 환불할 금액입니다."),
        )
        .compute_reading(
            &["open_amount"],
            open,
            &[
                "kind",
                "state",
                "order_id.is_closed",
                "invoice_rule",
                "quantity",
                "unit_price",
                "discount",
                "currency_id",
                "invoiced_amount",
            ],
            &[currency::MODEL],
        )
        .constraint(&["invoice_rule", "product_id", "tax_ids"], check_rule)
        .on_change(&["invoice_rule"], keep_rule)
        .done()
}

fn invoiced(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut sum = Dec::ZERO;
        if is_by_amount(tx, *id)? {
            for item in tx.links(MODEL, *id, "item_ids")? {
                sum = sum.add(said(tx, item)?)?;
            }
        }
        tx.assign(MODEL, *id, "invoiced_amount", sum)?;
    }
    Ok(())
}

fn open(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut open = Dec::ZERO;
        if is_by_amount(tx, *id)?
            && tx.text(MODEL, *id, "kind")? == ITEM
            && tx.text(MODEL, *id, "state")? == order::CONFIRMED
            && !tx.flag(MODEL, *id, "order_id.is_closed")?
        {
            open = whole(tx, *id)?.sub(tx.dec(MODEL, *id, "invoiced_amount")?)?;
        }
        tx.assign(MODEL, *id, "open_amount", open)?;
    }
    Ok(())
}

fn keep_refunds_below(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.dec(MODEL, *id, "invoiced_amount")?.is_negative() {
            return Err(super::progress::too_much_back(tx, *id)?);
        }
    }
    Ok(())
}

/// Goods are invoiced as they go out, piece by piece. For a part of their price there are down payments.
fn check_rule(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if !is_by_amount(tx, *id)? {
            continue;
        }
        if tx.text(MODEL, *id, "product_id.type")? == "goods" {
            return Err(refuse(
                "물품은 금액으로 나누어 청구할 수 없습니다. 먼저 받을 돈은 '선급금 청구'로 하십시오.",
            ));
        }
        let taxes = tx.links(MODEL, *id, "tax_ids")?;
        if counts_pieces(&tax::engine(tx, &taxes)?) {
            return Err(refuse(
                "개수마다 붙는 세금이 있는 품목은 금액으로 나누어 청구할 수 없습니다.",
            ));
        }
    }
    Ok(())
}

/// Invoices over parts of an amount would count as the whole quantity.
fn keep_rule(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let order = crate::must(tx.link(MODEL, *id, "order_id")?, "주문")?;
        order::check_open(tx, order)?;
        let live = field("sale_line_id")
            .eq(*id)
            .and(field("state").ne("cancelled"));
        if !is_by_amount(tx, *id)?
            && !tx.flag(MODEL, *id, "is_goods")?
            && tx.count(entry::LINE, live)? > 0
        {
            return Err(refuse(
                "이미 송장이 있는 품목의 '청구 기준'은 '금액으로'로만 바꿀 수 있습니다. 송장을 먼저 취소하십시오.",
            ));
        }
    }
    Ok(())
}

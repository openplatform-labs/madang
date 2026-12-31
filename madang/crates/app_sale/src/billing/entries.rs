//! What entries know of orders.

use crate::{deposit, line, order, refuse};
use app_account::entry::{self, Kind};
use app_account::{account, settings};
use app_crm::OWN;
use mbase::{Dec, Error, Res, Round};
use mkernel::*;
use std::collections::BTreeSet;

pub(crate) const ACCOUNT: &str = "deposit_account_id";
/// The field of an invoice item that names the line of the order.
pub(super) const LINE: &str = "sale_line_id";
/// "선수금" in the chart that `app_account` brings along.
const ADVANCES: &str = "account.account/2030";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(entry::LINE)
        .field(
            LINE,
            many2one("판매 품목", line::MODEL)
                .on_delete_restrict()
                .readonly()
                .carried(),
        )
        .field(
            "sale_order_id",
            many2one("판매 주문", order::MODEL)
                .on_delete_restrict()
                .readonly()
                .carried()
                .indexed(),
        )
        .field(
            "sale_deposit_id",
            many2one("선급금", deposit::MODEL)
                .on_delete_restrict()
                .readonly()
                .carried(),
        )
        .field(
            "sale_deposit_amount",
            money("선급금에서 차지하는 금액", "currency_id")
                .readonly()
                .carried()
                .help("이 문서가 송장일 때의 부호입니다. 선급금을 빼는 줄은 0보다 작습니다."),
        )
        .field("is_deduction", boolean("선급금 빼기").readonly().carried())
        .constraint(
            &["sale_order_id.currency_id", "currency_id"],
            check_currency,
        )
        .constraint(
            &["quantity", "refund_of", "sale_deposit_id"],
            check_whole_deposit,
        )
        .on_change(
            &["quantity", "unit_price", "discount", "tax_ids"],
            keep_deposit,
        )
        .permit(OWN, "r", field("move_id").allows(Access::Read))
        .done()?;
    b.extend(entry::MODEL)
        .field(
            "sale_order_ids",
            many2many("판매 주문", order::MODEL).stored(),
        )
        .field(
            "sale_order_id",
            many2one("판매 주문", order::MODEL)
                .stored()
                .help("여러 주문을 함께 청구했으면 비어 있습니다."),
        )
        .compute(
            &["sale_order_ids", "sale_order_id"],
            orders_of,
            &["item_ids.sale_order_id"],
        )
        .permit(OWN, "r", field("sale_order_ids").allows(Access::Read))
        .done()?;
    b.extend(settings::MODEL)
        .field(
            ACCOUNT,
            many2one("선수금 계정", account::MODEL)
                .on_delete_restrict()
                .limit_to(account::usable("company_id"))
                .default_with(advances)
                .help("주문의 선급금을 청구하면 매출 대신 여기에 적습니다."),
        )
        .done()
}

pub(crate) fn seed(tx: &mut Tx) -> Res<()> {
    tx.seed_once("sale.accounts", use_advances)
}

fn use_advances(tx: &mut Tx) -> Res<()> {
    let open = field(ACCOUNT).is_empty();
    let open = tx.search(settings::MODEL, open)?;
    let account = advances(tx)?;
    if !account.is_empty() && !open.is_empty() {
        tx.write(settings::MODEL, &open, vals! { ACCOUNT => account })?;
    }
    Ok(())
}

/// An installation may have another chart.
fn advances(tx: &mut Tx) -> Res<Value> {
    Ok(tx.xid(ADVANCES).map_or(Value::Null, Value::Ref))
}

fn orders_of(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut orders = BTreeSet::new();
        for item in tx.links(entry::MODEL, *id, "item_ids")? {
            orders.extend(tx.link(entry::LINE, item, "sale_order_id")?);
        }
        let orders: Vec<i64> = orders.into_iter().collect();
        let only = match orders.as_slice() {
            [only] => Some(*only),
            _ => None,
        };
        tx.assign(entry::MODEL, *id, "sale_order_id", only)?;
        tx.assign(entry::MODEL, *id, "sale_order_ids", orders)?;
    }
    Ok(())
}

fn check_currency(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let of_order = tx.link(entry::LINE, *id, "sale_order_id.currency_id")?;
        if of_order.is_some() && of_order != tx.link(entry::LINE, *id, "currency_id")? {
            return Err(refuse("주문에서 만든 송장의 '통화'는 바꿀 수 없습니다."));
        }
    }
    Ok(())
}

/// The amount of the row stands for all of it.
fn check_whole_deposit(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.link(entry::LINE, *id, "sale_deposit_id")?.is_none() {
            continue;
        }
        let Some(original) = tx.link(entry::LINE, *id, "refund_of")? else {
            continue;
        };
        if tx.dec(entry::LINE, *id, "quantity")? != tx.dec(entry::LINE, original, "quantity")? {
            return Err(refuse(
                "선급금 줄은 나누어 환불할 수 없습니다. 모두 환불하거나 0을 적으십시오.",
            ));
        }
    }
    Ok(())
}

/// The other invoices of the order count on the amount.
fn keep_deposit(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_deposit = tx.link(entry::LINE, *id, "sale_deposit_id")?.is_some();
        if is_deposit && !tx.is_new(entry::LINE, *id)? {
            return Err(refuse(
                "선급금 줄의 금액은 바꿀 수 없습니다. 줄을 지우고 주문에서 다시 청구하십시오.",
            ));
        }
    }
    Ok(())
}

/// A figure of an invoice item as the order sees it: nothing if the document is cancelled, and the other way round if
/// it is a refund.
pub(crate) fn signed(tx: &mut Tx, item: i64, name: &str) -> Res<Dec> {
    let figure = tx.dec(entry::LINE, item, name)?;
    as_seen(tx, item, figure)
}

/// The same for a figure that is known already.
pub(crate) fn as_seen(tx: &mut Tx, item: i64, figure: Dec) -> Res<Dec> {
    if tx.text(entry::LINE, item, "state")? == "cancelled" {
        return Ok(Dec::ZERO);
    }
    let kind = tx.text(entry::LINE, item, "move_kind")?;
    match Kind::from_code(&kind) {
        Some(kind) if kind.is_refund() => figure.neg(),
        Some(_) => Ok(figure),
        None => Err(Error::Bug(format!("an item is on a {kind:?}"))),
    }
}

/// How much of a line of the order an item invoices: money if the line is invoiced by its amount, and otherwise a
/// quantity.
pub(crate) fn much_of(tx: &mut Tx, item: i64, line: i64) -> Res<Dec> {
    if line::is_by_amount(tx, line)? {
        line::said(tx, item)
    } else {
        quantity_of(tx, item, line)
    }
}

/// How much of a line of the order an item invoices, in the unit of that line.
pub(crate) fn quantity_of(tx: &mut Tx, item: i64, line: i64) -> Res<Dec> {
    let quantity = signed(tx, item, "quantity")?;
    let from = tx.link(entry::LINE, item, "unit_id")?;
    let to = tx.link(line::MODEL, line, "unit_id")?;
    match (from, to) {
        (Some(from), Some(to)) if from != to => {
            line::in_unit(tx, quantity, from, to, Round::HalfUp)
        }
        _ => Ok(quantity),
    }
}

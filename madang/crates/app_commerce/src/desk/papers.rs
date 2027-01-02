//! Their orders, what has gone out for them, and what was billed.

use super::{amount, bad, day, denied, own, page, proof, rows, words};
use crate::member::Me;
use crate::order::{CHANNEL, MEMBER};
use crate::quote::{ACCEPTED, STATE};
use crate::{channel, mark};
use app_account::entry;
use app_sale::{line, order};
use app_stock::transfer;
use mbase::{Json, Res};
use mkernel::*;
use std::collections::BTreeMap;

/// Newest first.
const NEWEST: &str = "id desc";

/// What came in at another site of ours stays there, also for the same customer. What one of us wrote down, and what is from
/// before there were channels, belongs to no site.
fn elsewhere(me: &Me) -> Domain {
    field("channel_id.kind")
        .eq(channel::SITE)
        .and(field(CHANNEL).ne(me.channel))
}

/// What they have sent, also while we look at it again, and what was an order at some time. A quotation of ours is neither,
/// and what they have only asked about is with the quotations until they say yes.
pub(super) fn of_orders(me: &Me) -> Domain {
    field("commercial_id")
        .eq(me.customer)
        .and(field("company_id").eq(me.company))
        .and(
            field("confirmed_on").is_set().or(field(MEMBER)
                .is_set()
                .and(field(STATE).is_empty().or(field(STATE).eq(ACCEPTED)))),
        )
        .and(elsewhere(me).negate())
}

pub(super) fn of_shipments(me: &Me) -> Domain {
    field("sale_id.commercial_id")
        .eq(me.customer)
        .and(field("company_id").eq(me.company))
        .and(field("state").eq("done"))
        .and(field("sale_id").any(elsewhere(me)).negate())
}

/// One invoice may be for orders from two sites. Each of them shows it, or nobody would see what they owe.
pub(super) fn of_invoices(me: &Me) -> Domain {
    let none_elsewhere = field("sale_order_ids").any(elsewhere(me)).negate();
    let some_here = field("sale_order_ids").any(elsewhere(me).negate());
    field("commercial_id")
        .eq(me.customer)
        .and(field("company_id").eq(me.company))
        .and(field("kind").is_in(["sale_invoice", "sale_refund"]))
        .and(field("state").eq("posted"))
        .and(none_elsewhere.or(some_here))
}

/// Our words for it are not theirs.
fn state(tx: &mut Tx, id: i64) -> Res<&'static str> {
    Ok(match tx.text(order::MODEL, id, "state")?.as_str() {
        "cancelled" => "취소",
        "confirmed" => match tx.text(order::MODEL, id, "delivery_state")?.as_str() {
            "partial" => "일부 출고",
            "full" => "출고 완료",
            _ => "확정",
        },
        _ => "접수",
    })
}

pub(super) fn order(tx: &mut Tx, me: &Me, id: i64) -> Res<Json> {
    let mark = mark::of(tx, order::MODEL, id)?;
    tx.sudo(|tx| {
        let mut all = vec![
            ("mark", words(&mark)),
            ("name", words(&tx.text(order::MODEL, id, "name")?)),
            ("date", day(tx, order::MODEL, id, "date")?),
            ("state", words(state(tx, id)?)),
            (
                "reference",
                words(&tx.text(order::MODEL, id, "customer_ref")?),
            ),
        ];
        if me.sees_prices {
            all.push(("total", amount(tx.dec(order::MODEL, id, "total")?)));
            all.push((
                "currency",
                words(&tx.link_label(order::MODEL, id, "currency_id")?),
            ));
        }
        Ok(Json::obj(all))
    })
}

pub(super) fn orders(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    let (ids, has_more) = page(tx, order::MODEL, of_orders(me), NEWEST, body)?;
    mark::of_all(tx, order::MODEL, &ids)?;
    let mut found = Vec::new();
    for id in ids {
        found.push(order(tx, me, id)?);
    }
    Ok(rows(found, has_more))
}

pub(super) fn one_order(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    let mark = body.str("mark").map_err(|_| bad("mark"))?;
    let id = own(tx, order::MODEL, &of_orders(me), mark)?;
    let told = order(tx, me, id)?;
    tx.sudo(|tx| {
        Ok(Json::obj(vec![
            ("order", told),
            (
                "address",
                words(&tx.text(order::MODEL, id, "delivery_partner_id.address")?),
            ),
            ("lines", lines(tx, id, me.sees_prices, None)?),
        ]))
    })
}

/// The goods of an order, with the marks of those that are in `marks`.
pub(super) fn lines(
    tx: &mut Tx,
    id: i64,
    sees_prices: bool,
    marks: Option<&BTreeMap<i64, String>>,
) -> Res<Json> {
    let items = field("order_id").eq(id).and(field("kind").eq("item"));
    let mut lines = Vec::new();
    for item in tx.search(line::MODEL, items)? {
        let product = tx.link(line::MODEL, item, "product_id")?;
        let mut all = vec![
            (
                "name",
                words(&tx.link_label(line::MODEL, item, "product_id")?),
            ),
            ("quantity", amount(tx.dec(line::MODEL, item, "quantity")?)),
            ("unit", words(&tx.link_label(line::MODEL, item, "unit_id")?)),
            ("delivered", amount(tx.dec(line::MODEL, item, "delivered")?)),
        ];
        if let (Some(marks), Some(product)) = (marks, product) {
            all.push((
                "mark",
                words(marks.get(&product).map_or("", |it| it.as_str())),
            ));
        }
        if sees_prices {
            all.push(("price", amount(tx.dec(line::MODEL, item, "unit_price")?)));
            all.push(("discount", amount(tx.dec(line::MODEL, item, "discount")?)));
            all.push(("untaxed", amount(tx.dec(line::MODEL, item, "untaxed")?)));
        }
        lines.push(Json::obj(all));
    }
    Ok(Json::Arr(lines))
}

/// What an order comes to.
pub(super) fn sums(tx: &mut Tx, id: i64) -> Res<Vec<(&'static str, Json)>> {
    Ok(vec![
        ("untaxed", amount(tx.dec(order::MODEL, id, "untaxed")?)),
        ("tax", amount(tx.dec(order::MODEL, id, "tax")?)),
        ("total", amount(tx.dec(order::MODEL, id, "total")?)),
        (
            "currency",
            words(&tx.link_label(order::MODEL, id, "currency_id")?),
        ),
    ])
}

pub(super) fn shipments(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    let (ids, has_more) = page(tx, transfer::MODEL, of_shipments(me), NEWEST, body)?;
    let marks = mark::of_all(tx, transfer::MODEL, &ids)?;
    tx.sudo(|tx| {
        let mut found = Vec::new();
        for id in ids {
            let evidence = if me.sees_prices {
                proof::of_shipment(tx, id)?
            } else {
                Json::Null
            };
            found.push(Json::obj(vec![
                ("mark", words(marks.get(&id).map_or("", |it| it.as_str()))),
                ("evidence", evidence),
                ("name", words(&tx.text(transfer::MODEL, id, "name")?)),
                ("date", day(tx, transfer::MODEL, id, "done_date")?),
                (
                    "order",
                    words(&tx.text(transfer::MODEL, id, "sale_id.name")?),
                ),
            ]));
        }
        Ok(rows(found, has_more))
    })
}

pub(super) fn invoices(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    if !me.sees_prices {
        return Err(denied());
    }
    let (ids, has_more) = page(tx, entry::MODEL, of_invoices(me), NEWEST, body)?;
    let marks = mark::of_all(tx, entry::MODEL, &ids)?;
    tx.sudo(|tx| {
        let mut found = Vec::new();
        for id in ids {
            let is_refund = tx.text(entry::MODEL, id, "kind")? == "sale_refund";
            found.push(Json::obj(vec![
                ("mark", words(marks.get(&id).map_or("", |it| it.as_str()))),
                ("name", words(&tx.text(entry::MODEL, id, "name")?)),
                ("date", day(tx, entry::MODEL, id, "date")?),
                ("is_refund", Json::from(is_refund)),
                ("total", amount(tx.dec(entry::MODEL, id, "total")?)),
                ("open", amount(tx.dec(entry::MODEL, id, "residual")?)),
                (
                    "currency",
                    words(&tx.link_label(entry::MODEL, id, "currency_id")?),
                ),
            ]));
        }
        Ok(rows(found, has_more))
    })
}

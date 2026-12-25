//! Lets the story happen, each thing on its day.

use super::deals::{self, Deal, Row};
use super::story::{DAYS, What};
use super::{ago, whole, working};
use crate::{billing, delivery, deposit, must, order};
use app_account::{entry, matching};
use app_base::{demo, product, unit};
use app_stock::complete::{self, Rest};
use app_stock::plan::{self, Plan, Want};
use app_stock::{moves, returns, transfer, warehouse};
use mbase::{Date, Dec, Error, Res};
use mkernel::*;
use std::collections::BTreeMap;

pub(super) fn all(tx: &mut Tx) -> Res<()> {
    let mut orders: BTreeMap<&str, i64> = BTreeMap::new();
    for (days, key, what) in DAYS {
        let date = ago(tx, *days)?;
        if let What::Quote = what {
            let deal = deals::ALL.iter().find(|deal| deal.key == *key);
            let deal = deal.ok_or_else(|| Error::Bug(format!("the demo has no deal {key}")))?;
            orders.insert(key, tx.attempt(|tx| quote(tx, deal, date))?);
            continue;
        }
        let order = orders.get(key).copied();
        let order = order.ok_or_else(|| Error::Bug(format!("{key} has no quotation yet")))?;
        // All that follows from it is done at the end of an attempt, before the next thing happens.
        tx.attempt(|tx| happens(tx, order, date, what))
            .map_err(|error| Error::Bug(format!("{key}, {days} days ago: {error}")))?;
    }
    Ok(())
}

fn happens(tx: &mut Tx, order: i64, date: Date, what: &What) -> Res<()> {
    match what {
        What::Quote => Ok(()),
        What::Send => order::send(tx, order),
        What::Confirm => {
            order::confirm_on(tx, order, date)?;
            let planned = working(date.add_days(3)?)?;
            tx.set(order::MODEL, order, "ship_date", planned)
        }
        What::Arrive(vendor, note, goods) => arrive(tx, vendor, note, goods, date),
        What::Ship => ship(tx, order, None, date),
        What::ShipSome(goods) => ship(tx, order, Some(goods), date),
        What::Later(days) => {
            let date = working(tx.today().add_days(*days)?)?;
            tx.set(order::MODEL, order, "ship_date", date)
        }
        What::Return(code, quantity) => bring_back(tx, order, code, *quantity, date),
        What::Invoice => invoice(tx, order, date).map(|_| ()),
        What::Draft => {
            let bill = billing::due(tx, order)?;
            billing::create(tx, &[bill]).map(|_| ())
        }
        What::Deposit(percent) => {
            let currency = must(tx.link(order::MODEL, order, "currency_id")?, "통화")?;
            let step = app_base::currency::step(tx, currency)?;
            let total = tx.dec(order::MODEL, order, "total")?;
            let amount = mcalc::money::percent_of(total, whole(*percent)?, step)?;
            let made = billing::charge(tx, order, amount, &format!("선급금 {percent}%"))?;
            let deposits = tx.links(order::MODEL, order, "deposit_ids")?;
            tx.write(deposit::MODEL, &deposits, vals! { "date" => date })?;
            post(tx, made, date)
        }
        What::Pay => {
            let open = field("sale_order_ids")
                .eq(order)
                .and(field("kind").eq("sale_invoice"))
                .and(field("payment_state").is_in(["not_paid", "partial"]));
            let open = must(tx.find(entry::MODEL, open)?, "송장")?;
            tx.run_action(entry::MODEL, "pay", &[open], &vals! { "date" => date })?;
            Ok(())
        }
        What::Cancel => order::cancel(tx, order),
    }
}

/// Posts an invoice for everything that is due, or a refund.
pub(super) fn invoice(tx: &mut Tx, order: i64, date: Date) -> Res<i64> {
    let bill = billing::due(tx, order)?;
    let made = billing::create(tx, &[bill])?;
    let made = must(made.first().copied(), "송장")?;
    post(tx, made, date)?;
    settle(tx, order, made)?;
    Ok(made)
}

fn quote(tx: &mut Tx, deal: &Deal, date: Date) -> Res<i64> {
    let mut lines = Vec::new();
    for row in deal.rows {
        lines.push(Cmd::Create(line_of(tx, row)?));
    }
    let chance = match deal.chance {
        "" => None,
        name => Some(app_crm::demo::chance(tx, name)?),
    };
    let vals = vals! {
        "name" => tx.next_number(order::MODEL, date)?,
        "partner_id" => demo::partner(tx, deal.partner)?,
        "date" => date,
        "user_id" => demo::user(tx, deal.who)?,
        "lead_id" => chance,
        "customer_ref" => deal.customer_ref,
        "line_ids" => lines,
    };
    tx.create(order::MODEL, vals)
}

fn line_of(tx: &mut Tx, row: &Row) -> Res<Vals> {
    let (code, quantity) = match row {
        Row::Heading(text) => return Ok(vals! { "kind" => "section", "name" => *text }),
        Row::Note(text) => return Ok(vals! { "kind" => "note", "name" => *text }),
        Row::Item(code, quantity)
        | Row::In(code, quantity, _)
        | Row::For(code, quantity, _)
        | Row::With(code, quantity, _) => (*code, *quantity),
    };
    let product = demo::product(tx, code)?;
    let mut vals = vals! { "product_id" => product, "quantity" => quantity };
    match row {
        Row::In(_, _, name) => {
            let known = tx.find(unit::MODEL, field("name").eq(*name))?;
            vals.put("unit_id", must(known, "단위")?);
        }
        Row::For(_, _, price) => vals.put("unit_price", *price),
        Row::With(_, _, name) => {
            let template = tx.link(product::MODEL, product, "template_id")?;
            let own = field("template_id")
                .eq(template)
                .and(field("value_id.name").eq(*name));
            let option = must(tx.find(product::OPTION, own)?, "옵션")?;
            vals.put("option_ids", vec![option]);
        }
        _ => {}
    }
    Ok(vals)
}

/// Goods that a vendor sends us, to the usual place.
fn arrive(
    tx: &mut Tx,
    vendor: &str,
    note: &str,
    goods: &[(&str, i64, i64)],
    date: Date,
) -> Res<()> {
    let mut wants = Vec::new();
    for (code, quantity, cost) in goods {
        let product = demo::product(tx, code)?;
        wants.push(Want {
            product,
            quantity: whole(*quantity)?,
            unit: must(tx.link(product::MODEL, product, "unit_id")?, "단위")?,
            set: vals! { "unit_cost" => *cost },
        });
    }
    let company = tx.xid("base.company")?;
    let plan = Plan {
        kind: transfer::Kind::In,
        warehouse: warehouse::of_company(tx, company)?,
        partner: Some(demo::partner(tx, vendor)?),
        date,
        origin: note.to_string(),
        set: Vals::new(),
        wants,
    };
    let made = must(plan::create(tx, &plan)?, "입고")?;
    complete::complete(tx, made, date)
}

/// Sends what is planned for the order, or only some of it.
fn ship(tx: &mut Tx, order: i64, only: Option<&[(&str, i64)]>, date: Date) -> Res<()> {
    let open = field(delivery::ORDER)
        .eq(order)
        .and(field("state").is_in(delivery::UNFINISHED));
    let open = must(tx.find(transfer::MODEL, open)?, "출고")?;
    let mut entries = complete::planned(tx, open)?;
    if let Some(goods) = only {
        for entry in &mut entries {
            let own = tx.link(moves::MODEL, entry.move_id, "product_id")?;
            let mut quantity = Dec::ZERO;
            for (code, count) in goods {
                if own == Some(demo::product(tx, code)?) {
                    quantity = whole(*count)?;
                }
            }
            entry.quantity = quantity;
        }
    }
    complete::complete_with(tx, open, &entries, Rest::Later, date)?;
    Ok(())
}

fn bring_back(tx: &mut Tx, order: i64, code: &str, quantity: i64, date: Date) -> Res<()> {
    let product = demo::product(tx, code)?;
    let gone = field("sale_line_id.order_id")
        .eq(order)
        .and(field("product_id").eq(product))
        .and(field("state").eq("done"));
    let gone = must(tx.find(moves::MODEL, gone)?, "출고 품목")?;
    let from = must(tx.link(moves::MODEL, gone, "transfer_id")?, "출고")?;
    let back = returns::create_for(tx, from, &[(gone, whole(quantity)?)], date)?;
    complete::complete(tx, back, date)
}

fn post(tx: &mut Tx, invoice: i64, date: Date) -> Res<()> {
    tx.set(entry::MODEL, invoice, "invoice_date", date)?;
    entry::post(tx, &[invoice])?;
    Ok(())
}

/// A refund is taken off what the customer still owes for the same order.
fn settle(tx: &mut Tx, order: i64, refund: i64) -> Res<()> {
    if tx.text(entry::MODEL, refund, "kind")? != "sale_refund" {
        return Ok(());
    }
    let owed = field("move_id.sale_order_ids")
        .eq(order)
        .and(field("state").eq("posted"))
        .and(field("kind").eq("due"));
    let owed = tx.search(entry::LINE, owed)?;
    matching::settle(tx, &owed).map(|_| ())
}

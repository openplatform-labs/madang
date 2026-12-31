//! Drafts of bills from orders.

use super::LINK;
use super::take::typed;
use crate::line::{self, exact, progress};
use crate::{gap, must, order, refuse, work};
use app_account::entry::{self, Kind, LINE};
use app_account::invoice;
use app_base::{product, unit};
use mbase::{Date, Dec, Res, Round};
use mcalc::money;
use mkernel::*;
use std::collections::BTreeMap;

/// How much of an order goes on a bill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    /// What the vendor may bill now.
    Owed,
    /// All that was ordered, for a bill that comes before the goods.
    Ordered,
}

/// Drafts the bills for these orders: one for each company, vendor and currency. If the vendor has billed too much, it
/// is a refund. Lines without anything to bill are left out; if nothing is left, this fails. The caller has checked that
/// the user may see the orders.
pub fn create(
    tx: &mut Tx,
    orders: &[i64],
    what: What,
    date: Option<Date>,
    reference: &str,
) -> Res<Vec<i64>> {
    create_parts(tx, orders, what, date, reference, &BTreeMap::new())
}

/// The same with the amounts for lines that are billed by their amount. All that is open goes on the bill for a line that
/// is not named.
fn create_parts(
    tx: &mut Tx,
    orders: &[i64],
    what: What,
    date: Option<Date>,
    reference: &str,
    parts: &BTreeMap<i64, Dec>,
) -> Res<Vec<i64>> {
    work(tx, |tx| {
        let mut groups: BTreeMap<(i64, i64, i64), Vec<i64>> = BTreeMap::new();
        for order in orders {
            if !order::is_confirmed(tx, *order)? {
                return Err(refuse("발주한 것만 청구서를 적을 수 있습니다."));
            }
            let key = (
                must(tx.link(order::MODEL, *order, "company_id")?, "회사")?,
                must(tx.link(order::MODEL, *order, "partner_id")?, "공급처")?,
                must(tx.link(order::MODEL, *order, "currency_id")?, "통화")?,
            );
            groups.entry(key).or_default().push(*order);
        }
        let mut made = Vec::new();
        for ((company, partner, currency), orders) in groups {
            let mut vals = vals! {
                "company_id" => company,
                "partner_id" => partner,
                "currency_id" => currency,
                "invoice_date" => date,
                "ref" => reference,
            };
            if let Some(term) = common_term(tx, &orders)? {
                vals.put("term_id", term);
            }
            made.extend(tx.in_company(Some(company), |tx| draft(tx, &orders, what, vals, parts))?);
        }
        for bill in &made {
            let items = tx.links(entry::MODEL, *bill, "item_ids")?;
            gap::settle_accounts(tx, &items)?;
        }
        if made.is_empty() {
            return Err(refuse(
                "청구서에 적을 것이 없습니다. 이미 모두 적었거나 아직 물건을 받지 않았습니다.",
            ));
        }
        Ok(made)
    })
}

/// What all of these orders agree on. Otherwise that of the vendor counts.
fn common_term(tx: &mut Tx, orders: &[i64]) -> Res<Option<i64>> {
    let mut terms = Vec::new();
    for order in orders {
        terms.push(tx.link(order::MODEL, *order, "term_id")?);
    }
    terms.dedup();
    Ok(match terms.as_slice() {
        [one] => *one,
        _ => None,
    })
}

fn draft(
    tx: &mut Tx,
    orders: &[i64],
    what: What,
    vals: Vals,
    parts: &BTreeMap<i64, Dec>,
) -> Res<Option<i64>> {
    let mut items = Vec::new();
    let mut names = Vec::new();
    for order in orders {
        let mut own = Vec::new();
        for line in order::lines_of(tx, *order)? {
            if line::is_by_amount(tx, line)? {
                let amount = match parts.get(&line) {
                    Some(amount) => *amount,
                    None => tx.dec(line::MODEL, line, "open_amount")?,
                };
                if !amount.is_zero() {
                    own.push(part(tx, line, amount)?);
                }
                continue;
            }
            let quantity = open(tx, line, what)?;
            for (source, quantity) in sources(tx, line, quantity)? {
                own.push(item(tx, line, quantity)?.set("refund_of", source));
            }
        }
        if own.is_empty() {
            continue;
        }
        let name = tx.text(order::MODEL, *order, "name")?;
        if orders.len() > 1 {
            items.push(vals! { "kind" => "section", "name" => name.as_str() });
        }
        names.push(name);
        items.extend(own);
    }
    if items.is_empty() {
        return Ok(None);
    }
    let vals = vals.set("origin", names.join(", "));
    let bill = invoice::create(tx, Kind::PurchaseBill, vals.clone(), items.clone())?;
    if !tx.dec(entry::MODEL, bill, "total")?.is_negative() {
        return Ok(Some(bill));
    }
    // What we get back is told without a sign.
    tx.delete(entry::MODEL, &[bill])?;
    for item in &mut items {
        if item.has("quantity") {
            let quantity = item.dec("quantity")?.neg()?;
            item.put("quantity", quantity);
        }
    }
    invoice::create(tx, Kind::PurchaseRefund, vals, items).map(Some)
}

/// The bill items that a quantity is for. Only what goes back has any.
fn sources(tx: &mut Tx, line: i64, quantity: Dec) -> Res<Vec<(Option<i64>, Dec)>> {
    if quantity.is_zero() {
        return Ok(Vec::new());
    }
    if !quantity.is_negative() {
        return Ok(vec![(None, quantity)]);
    }
    let unit = tx.link(line::MODEL, line, "product_id.unit_id")?;
    let mut parts = Vec::new();
    for (source, part) in invoice::sources(tx, LINK, line, quantity.neg()?, unit)? {
        parts.push((source, part.neg()?));
    }
    Ok(parts)
}

/// In the unit in which the product is counted.
fn open(tx: &mut Tx, line: i64, what: What) -> Res<Dec> {
    let found = progress(tx, line)?;
    match what {
        What::Owed => Ok(found.owed),
        What::Ordered => {
            let ordered = tx.dec(line::MODEL, line, "needed")?;
            Ok(ordered.max(found.received).sub(found.billed)?)
        }
    }
}

/// An item for so much of a line, in the unit of the order if that can tell it exactly.
pub(super) fn item(tx: &mut Tx, line: i64, quantity: Dec) -> Res<Vals> {
    let product = must(tx.link(line::MODEL, line, "product_id")?, "상품")?;
    let own = must(tx.link(product::MODEL, product, "unit_id")?, "단위")?;
    let unit = must(tx.link(line::MODEL, line, "unit_id")?, "단위")?;
    let price = tx.dec(line::MODEL, line, "unit_price")?;
    let told = exact(tx, quantity, own, unit)?.round_digits(4)?;
    let (told, unit, price) = if exact(tx, told, unit, own)? == quantity {
        (told, unit, price)
    } else {
        let price = unit::convert_price(tx, price, unit, own)?.round_digits(4)?;
        (
            quantity.round_step(unit::step(tx, own)?, Round::HalfUp)?,
            own,
            price,
        )
    };
    Ok(vals! {
        LINK => line,
        "product_id" => product,
        "name" => tx.text(line::MODEL, line, "name")?,
        "quantity" => told,
        "unit_id" => unit,
        "unit_price" => price,
        "discount" => tx.dec(line::MODEL, line, "discount")?,
        "tax_ids" => tx.links(line::MODEL, line, "tax_ids")?,
    })
}

/// An item for so much money of a line that is billed by its amount. It names no item that it refunds: a part of an amount
/// is none of a quantity.
pub(super) fn part(tx: &mut Tx, line: i64, amount: Dec) -> Res<Vals> {
    let own = line::share(tx, line, amount)?;
    Ok(vals! {
        LINK => line,
        "product_id" => tx.link(line::MODEL, line, "product_id")?,
        "name" => tx.text(line::MODEL, line, "name")?,
        "quantity" => own.quantity,
        "unit_id" => tx.link(line::MODEL, line, "unit_id")?,
        "unit_price" => own.unit_price,
        "discount" => own.discount,
        "tax_ids" => tx.links(line::MODEL, line, "tax_ids")?,
    })
}

/// Before the goods are here, only a bill for all that was ordered makes sense.
pub(crate) fn prefill(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Vals> {
    let mut is_owed = false;
    for id in ids {
        let state = tx.text(order::MODEL, *id, "invoice_state")?;
        is_owed = is_owed || matches!(state.as_str(), "to_bill" | "refund");
    }
    let mut rows = Vec::new();
    for line in open_parts(tx, ids)? {
        let open = tx.dec(line::MODEL, line, "open_amount")?;
        let name = line::what(tx, line)?;
        rows.push(Cmd::Create(vals! {
            "id" => line,
            "line" => format!("{name} (남은 {})", open.grouped(money::digits(open))),
            "amount" => open,
        }));
    }
    Ok(vals! { "date" => tx.today(), "ahead" => !is_owed, "parts" => rows })
}

/// The lines of these orders that have an amount left to be billed.
fn open_parts(tx: &mut Tx, orders: &[i64]) -> Res<Vec<i64>> {
    let mut found = Vec::new();
    for order in orders {
        for line in order::lines_of(tx, *order)? {
            if !tx.dec(line::MODEL, line, "open_amount")?.is_zero() {
                found.push(line);
            }
        }
    }
    Ok(found)
}

/// What the dialog says of the lines that are billed by their amount.
fn told_parts(tx: &mut Tx, orders: &[i64], args: &Vals) -> Res<BTreeMap<i64, Dec>> {
    let open = open_parts(tx, orders)?;
    if orders.len() > 1 && !open.is_empty() {
        return Err(refuse(
            "금액으로 청구받는 품목이 있는 발주는 하나씩 청구서를 적으십시오. 이번 금액을 적어야 합니다.",
        ));
    }
    let mut parts = BTreeMap::new();
    for row in args.rows("parts") {
        let line = row.int("id")?;
        if !open.contains(&line) {
            return Err(refuse(
                "그 사이에 바뀐 품목이 있습니다. 창을 닫고 다시 열어 주십시오.",
            ));
        }
        parts.insert(line, typed(&row, "amount")?);
    }
    Ok(parts)
}

pub(crate) fn bill_action(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    for id in ids {
        if !tx.may_record(order::MODEL, *id, Access::Update)? {
            return Err(refuse("볼 수 없는 발주입니다."));
        }
    }
    let what = if args.flag("ahead") {
        What::Ordered
    } else {
        What::Owed
    };
    let date = args.date("date").ok();
    let parts = told_parts(tx, ids, args)?;
    let made = create_parts(tx, ids, what, date, &args.text("ref"), &parts)?;
    if !tx.has_group(app_account::USER)? {
        tx.notice("초안을 만들었습니다. 회계에서 전기하면 확정됩니다.");
    }
    Ok(match made.as_slice() {
        [one] => Outcome::open(entry::MODEL, *one),
        many => Outcome::OpenList {
            model: entry::MODEL.to_string(),
            domain: field("id").is_in(many.to_vec()),
            title: "만든 청구서".to_string(),
        },
    })
}

/// The bill of an item, if it is a draft.
pub(super) fn is_on(tx: &mut Tx, bill: i64, line: i64) -> Res<bool> {
    for item in tx.links(entry::MODEL, bill, "item_ids")? {
        if tx.link(LINE, item, LINK)? == Some(line) {
            return Ok(true);
        }
    }
    Ok(false)
}

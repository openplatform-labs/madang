//! From the request to the order, and back.

use super::{MODEL, guards, lines_of};
use crate::{bill, company, line, must, receipt, refuse, work};
use app_base::{partner, product, vendor};
use app_stock::transfer;
use mbase::{Date, Dec, Error, Res};
use mcalc::ledger::{self, Document, State};
use mkernel::*;

fn go(tx: &mut Tx, id: i64, to: State) -> Res<()> {
    let from = tx.text(MODEL, id, "state")?;
    let from = ledger::from_code(&from).unwrap_or(State::Draft);
    ledger::check_move(Document::Purchase, from, to)?;
    tx.set(MODEL, id, "state", ledger::code(to))
}

/// Orders on this day, or asks for approval if the user may not order for so much. Tells whether it is ordered. A
/// confirmed order expects its goods, and its partner is a vendor.
pub fn confirm(tx: &mut Tx, order: i64, date: Date) -> Res<bool> {
    work(tx, |tx| {
        check_complete(tx, order)?;
        guards::check_used(tx, order)?;
        // The rate of this day decides what the order comes to.
        tx.set(MODEL, order, "ordered_date", date)?;
        let company = must(tx.link(MODEL, order, "company_id")?, "회사")?;
        let total = tx.dec(MODEL, order, "book_total")?;
        if company::may_order(tx, company, total)? {
            give(tx, order)?;
            return Ok(true);
        }
        tx.set(MODEL, order, "ordered_date", Value::Null)?;
        go(tx, order, State::ToApprove)?;
        Ok(false)
    })
}

/// Orders what waits for approval. The caller has seen to it that the user may approve.
pub fn approve(tx: &mut Tx, order: i64, date: Date) -> Res<()> {
    work(tx, |tx| {
        guards::check_used(tx, order)?;
        tx.set(MODEL, order, "ordered_date", date)?;
        give(tx, order)
    })
}

fn give(tx: &mut Tx, order: i64) -> Res<()> {
    let vals = vals! {
        "agreed_on" => tx.date(MODEL, order, "ordered_date")?,
        "due" => tx.date(MODEL, order, "expected")?,
        "approved_total" => tx.dec(MODEL, order, "book_total")?,
    };
    tx.write(MODEL, &[order], vals)?;
    go(tx, order, State::Confirmed)?;
    let vendor = must(tx.link(MODEL, order, "partner_id")?, "공급처")?;
    if !tx.flag(partner::MODEL, vendor, "is_vendor")? {
        tx.set(partner::MODEL, vendor, "is_vendor", true)?;
    }
    let lines = lines_of(tx, order)?;
    for line in &lines {
        remember_price(tx, vendor, *line)?;
    }
    receipt::cover(tx, order, &lines)
}

fn check_complete(tx: &mut Tx, order: i64) -> Res<()> {
    let mut has_items = false;
    for line in lines_of(tx, order)? {
        let is_wanted = tx.dec(line::MODEL, line, "quantity")?.is_positive();
        has_items = has_items || is_wanted;
        if !is_wanted {
            let name = line::what(tx, line)?;
            return Err(Error::Invalid(format!(
                "'수량'이 0인 품목이 있습니다({name}). 수량을 적거나 줄을 지우십시오."
            )));
        }
    }
    if !has_items {
        return Err(refuse("품목이 없습니다. 살 상품을 먼저 더하십시오."));
    }
    Ok(())
}

/// The first price of a vendor for a product is noted, so that the next order starts with it.
fn remember_price(tx: &mut Tx, vendor: i64, line: i64) -> Res<()> {
    let product = must(tx.link(line::MODEL, line, "product_id")?, "상품")?;
    let template = tx.link(product::MODEL, product, "template_id")?;
    let known = field("partner_id.commercial_id")
        .eq(vendor)
        .and(field("template_id").eq(template));
    let price = tx.dec(line::MODEL, line, "unit_price")?;
    if price.is_zero() || tx.count(vendor::MODEL, known)? > 0 {
        return Ok(());
    }
    let vals = vals! {
        "partner_id" => vendor,
        "template_id" => template,
        "unit_id" => tx.link(line::MODEL, line, "unit_id")?,
        "currency_id" => tx.link(line::MODEL, line, "currency_id")?,
        "price" => price,
        "discount" => tx.dec(line::MODEL, line, "discount")?,
        "company_id" => tx.link(line::MODEL, line, "order_id.company_id")?,
    };
    tx.create(vendor::MODEL, vals)?;
    Ok(())
}

/// Gives an order up. What has come or is billed has to go back first; what is still expected is cancelled.
pub fn cancel(tx: &mut Tx, order: i64) -> Res<()> {
    work(tx, |tx| {
        let lines = lines_of(tx, order)?;
        for line in &lines {
            if !tx.dec(line::MODEL, *line, "received")?.is_zero() {
                return Err(refuse(
                    "이미 받은 물건이 있습니다. 먼저 반품하거나, 더 받지 않으려면 '남은 입고 취소'를 쓰십시오.",
                ));
            }
        }
        bill::let_go(tx, &lines)?;
        receipt::cancel_open(tx, &lines)?;
        go(tx, order, State::Cancelled)
    })
}

/// Settles for what has come: the quantities of goods become what was received, and nothing more is expected.
pub fn stop(tx: &mut Tx, order: i64) -> Res<()> {
    work(tx, |tx| {
        for line in lines_of(tx, order)? {
            if line::is_goods(tx, line)? {
                let received = tx.dec(line::MODEL, line, "received")?;
                tx.set(line::MODEL, line, "quantity", received)?;
            }
        }
        Ok(())
    })
}

/// Begins again with a cancelled order. One for which goods had come stays as it is.
pub fn reopen(tx: &mut Tx, order: i64) -> Res<()> {
    work(tx, |tx| {
        let came = field("purchase_id")
            .eq(order)
            .and(field("state").eq("done"));
        if tx.count(transfer::MODEL, came)? > 0 {
            return Err(refuse(
                "물건을 받았던 발주입니다. 복사해서 새 발주를 만드십시오.",
            ));
        }
        go(tx, order, State::Draft)?;
        let vals = vals! {
            "ordered_date" => Value::Null,
            "agreed_on" => Value::Null,
            "due" => Value::Null,
            "approved_total" => Dec::ZERO,
        };
        tx.write(MODEL, &[order], vals)
    })
}

/// What a dialog or a list asks for is checked with the rights of the user before the program goes on without them.
fn check_may(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if !tx.may_record(MODEL, *id, Access::Update)? {
            return Err(refuse("바꿀 수 없는 발주입니다."));
        }
    }
    Ok(())
}

pub(super) fn send_action(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    for id in ids {
        go(tx, *id, State::Sent)?;
    }
    Ok(Outcome::Done)
}

pub(super) fn confirm_action(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    check_may(tx, ids)?;
    let today = tx.today();
    let mut waiting = 0usize;
    for id in ids {
        if !confirm(tx, *id, today)? {
            waiting = waiting.saturating_add(1);
        }
    }
    Ok(match (waiting, ids.len()) {
        (0, 1) => Outcome::Notice("발주했습니다. 입고 예정을 만들었습니다.".to_string()),
        (0, all) => Outcome::Notice(format!("{all}건을 발주했습니다.")),
        (_, 1) => Outcome::Notice("승인 한도를 넘어 구매 관리자의 승인을 기다립니다.".to_string()),
        (some, _) => Outcome::Notice(format!("{some}건은 구매 관리자의 승인을 기다립니다.")),
    })
}

pub(super) fn approve_action(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    check_may(tx, ids)?;
    let today = tx.today();
    for id in ids {
        approve(tx, *id, today)?;
    }
    Ok(Outcome::Notice(match ids.len() {
        1 => "승인하고 발주했습니다.".to_string(),
        many => format!("{many}건을 승인하고 발주했습니다."),
    }))
}

/// The one who asked finds the reason in the history of the order.
pub(super) fn reject_action(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    check_may(tx, ids)?;
    let reason = args.text("reason");
    if reason.is_empty() {
        return Err(refuse("'반려하는 사유'을 적으십시오."));
    }
    for id in ids {
        tx.post(MODEL, *id, &format!("반려: {reason}"))?;
        cancel(tx, *id)?;
    }
    Ok(Outcome::Notice("반려했습니다.".to_string()))
}

/// Opens what is expected for these orders.
pub(super) fn receive_action(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let open = field("purchase_id")
        .is_in(ids.to_vec())
        .and(field("return_of_id").is_empty())
        .and(field("state").not_in(["done", "cancelled"]));
    let found = tx.search(transfer::MODEL, open.clone())?;
    Ok(match found.as_slice() {
        [one] => Outcome::open(transfer::MODEL, *one),
        _ => Outcome::OpenList {
            model: transfer::MODEL.to_string(),
            domain: open,
            title: "받을 물건".to_string(),
        },
    })
}

pub(super) fn stop_action(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    check_may(tx, ids)?;
    for id in ids {
        stop(tx, *id)?;
    }
    Ok(Outcome::Notice(
        "남은 입고를 취소하고 발주 수량을 받은 만큼으로 줄였습니다.".to_string(),
    ))
}

pub(super) fn cancel_action(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    check_may(tx, ids)?;
    for id in ids {
        cancel(tx, *id)?;
    }
    Ok(Outcome::Done)
}

pub(super) fn reopen_action(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    check_may(tx, ids)?;
    for id in ids {
        reopen(tx, *id)?;
    }
    Ok(Outcome::Done)
}

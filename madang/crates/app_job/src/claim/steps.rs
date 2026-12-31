//! From one turn to the next: begun, claimed, agreed to and invoiced.

use super::figures::{NONE, bill_of};
use super::{ACCEPTED, ASKED, DRAFT, HELD, MODEL, fixed, lines};
use crate::axis::SALE_LINE;
use crate::{job, must, refuse};
use app_account::entry::{self, Kind};
use app_sale::{billing, order};
use mbase::{Date, Error, Res};
use mkernel::*;
use std::collections::BTreeSet;

pub(super) fn nothing_to_claim() -> Error {
    refuse(
        "기성으로 청구할 계약이 없습니다. 판매 주문을 확정하고, 품목에 이 프로젝트의 '작업'을 고르고 '청구 기준'을 '금액으로'로 하십시오. 물품은 기성이 아니라 출고한 만큼 청구합니다.",
    )
}

/// The turn of a contract that has no invoice yet.
pub(super) fn unfinished(tx: &mut Tx, order: Option<i64>, but: Option<i64>) -> Res<Option<i64>> {
    let mut open = field("order_id")
        .eq(order)
        .and(field("invoice_state").eq(NONE));
    if let Some(but) = but {
        open = open.and(field("id").ne(but));
    }
    tx.sudo(|tx| tx.find(MODEL, open))
}

/// The contracts of a project that have lines to claim.
fn contracts(tx: &mut Tx, job: i64) -> Res<Vec<i64>> {
    tx.sudo(|tx| {
        let own = field("job_element_id.job_id").eq(job);
        let mut orders = BTreeSet::new();
        for id in tx.search(SALE_LINE, own)? {
            orders.extend(tx.link(SALE_LINE, id, "order_id")?);
        }
        let mut found = Vec::new();
        for order in orders {
            if !lines::of_order(tx, job, order)?.is_empty() {
                found.push(order);
            }
        }
        Ok(found)
    })
}

/// The turn that is being worked on, or a new one with every line of the contract. Runs with the rights of the user.
pub fn open(tx: &mut Tx, job: i64, order: i64) -> Res<i64> {
    if let Some(found) = unfinished(tx, Some(order), None)? {
        if tx.link(MODEL, found, "job_id")? == Some(job) {
            return Ok(found);
        }
        return Err(refuse(
            "이 계약에는 다른 프로젝트의 기성 청구가 아직 끝나지 않았습니다. 그것이 송장이 된 뒤에 만드십시오.",
        ));
    }
    let vals = vals! {
        "job_id" => job,
        "order_id" => order,
        HELD => tx.dec(job::MODEL, job, HELD)?,
    };
    tx.create(MODEL, vals)
}

pub(super) fn open_action(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let [job] = ids else {
        return Err(refuse("프로젝트 하나를 고르십시오."));
    };
    let known = contracts(tx, *job)?;
    let order = match (args.link("order"), known.as_slice()) {
        (Ok(order), _) if known.contains(&order) => order,
        (Ok(_), _) => {
            return Err(refuse(
                "이 프로젝트의 계약이 아니거나 기성으로 청구할 품목이 없는 주문입니다.",
            ));
        }
        (_, []) => return Err(nothing_to_claim()),
        (_, [only]) => *only,
        _ => {
            return Ok(Outcome::Dialog {
                name: "job.claim".to_string(),
                args: Vals::new(),
            });
        }
    };
    let made = open(tx, *job, order)?;
    Ok(Outcome::open(MODEL, made))
}

fn check_state(tx: &mut Tx, id: i64, wanted: &str) -> Res<()> {
    if tx.text(MODEL, id, "state")? != wanted {
        return Err(refuse(
            "다른 사람이 이미 처리했습니다. 화면을 다시 여십시오.",
        ));
    }
    Ok(())
}

/// What an invoice for the turn would be refused for is refused here already.
fn check_bill(tx: &mut Tx, id: i64) -> Res<()> {
    let Some(bill) = bill_of(tx, id)? else {
        return Err(refuse(
            "이번에 청구할 금액이 없습니다. '누계(%)'나 '이번까지 누계'를 앞에서 청구한 것보다 크게 적으십시오.",
        ));
    };
    billing::preview(tx, &bill).map(|_| ())
}

/// Hands the claim to the customer. `false` if the contract or its invoices have changed since it was written: then it
/// has the new amounts, and somebody has to look at them first.
pub fn ask(tx: &mut Tx, id: i64) -> Res<bool> {
    tx.together(|tx| {
        check_state(tx, id, DRAFT)?;
        if lines::refresh(tx, id)? {
            return Ok(false);
        }
        check_bill(tx, id)?;
        if tx.int(MODEL, id, "turn")? == 0 {
            let order = tx.link(MODEL, id, "order_id")?;
            let turn = tx.sudo(|tx| {
                let mut last = 0i64;
                for other in tx.search(MODEL, field("order_id").eq(order))? {
                    last = last.max(tx.int(MODEL, other, "turn")?);
                }
                Ok(last.saturating_add(1))
            })?;
            tx.set(MODEL, id, "turn", turn)?;
        }
        tx.set(MODEL, id, "state", ASKED)?;
        Ok(true)
    })
}

pub(super) fn ask_action(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let mut is_asked = true;
    for id in ids {
        is_asked &= ask(tx, *id)?;
    }
    Ok(Outcome::Notice(if is_asked {
        "청구했습니다.".to_string()
    } else {
        "계약이나 송장이 바뀌어 다시 셈했습니다. 보고 다시 누르십시오.".to_string()
    }))
}

/// The customer has agreed to what the lines say. Makes the invoice, as a draft for whoever keeps the books.
pub fn accept(tx: &mut Tx, id: i64) -> Res<i64> {
    tx.together(|tx| {
        check_state(tx, id, ASKED)?;
        tx.set(MODEL, id, "state", ACCEPTED)?;
        make(tx, id)
    })
}

/// The same once more after the invoice was cancelled.
pub fn bill(tx: &mut Tx, id: i64) -> Res<i64> {
    tx.together(|tx| {
        check_state(tx, id, ACCEPTED)?;
        if tx.text(MODEL, id, "invoice_state")? != NONE {
            return Err(refuse("이미 송장이 있습니다."));
        }
        make(tx, id)
    })
}

fn make(tx: &mut Tx, id: i64) -> Res<i64> {
    // The rest needs rights to the books that whoever is in charge doesn't have.
    if !tx.may_record(MODEL, id, Access::Update)? {
        return Err(refuse("바꿀 수 없는 기성 청구입니다."));
    }
    tx.sudo(|tx| {
        let bill = bill_of(tx, id)?;
        let bill = bill.ok_or_else(|| refuse("'인정받은 기성'을 적으십시오."))?;
        let held = lines::to_hold(tx, id)?;
        let made = billing::create(tx, &[bill])?;
        let invoice = made.first().copied();
        let invoice = invoice.ok_or_else(|| Error::Bug("no invoice for a claim".to_string()))?;
        if Kind::of(tx, invoice)?.is_refund() {
            return Err(refuse(
                "이번 기성보다 뺄 선급금이 더 큽니다. 기성을 더 청구하거나 선급금을 먼저 환불하십시오.",
            ));
        }
        let vals = vals! {
            "held" => held.min(tx.dec(entry::MODEL, invoice, "total")?),
            "origin" => origin(tx, id)?,
        };
        tx.write(entry::MODEL, &[invoice], vals)?;
        tx.set(MODEL, id, "invoice_id", invoice)?;
        Ok(invoice)
    })
}

/// The customer reads it, so it has the number of the order and not what we call the project.
fn origin(tx: &mut Tx, id: i64) -> Res<String> {
    let order = must(tx.link(MODEL, id, "order_id")?, "계약")?;
    let name = tx.text(order::MODEL, order, "name")?;
    Ok(format!("{name} {}차 기성", tx.int(MODEL, id, "turn")?))
}

pub(super) fn accept_action(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    for id in ids {
        accept(tx, *id)?;
    }
    Ok(Outcome::Notice("송장 초안을 만들었습니다.".to_string()))
}

pub(super) fn bill_action(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    for id in ids {
        bill(tx, *id)?;
    }
    Ok(Outcome::Notice("송장 초안을 만들었습니다.".to_string()))
}

/// Back to where it can be changed, as long as there is no invoice.
pub fn back(tx: &mut Tx, id: i64) -> Res<()> {
    tx.together(|tx| {
        let state = tx.text(MODEL, id, "state")?;
        let is_open =
            state == ASKED || state == ACCEPTED && tx.text(MODEL, id, "invoice_state")? == NONE;
        if !is_open {
            return Err(if state == DRAFT {
                refuse("이미 작성 중입니다.")
            } else {
                fixed()
            });
        }
        tx.set(MODEL, id, "state", DRAFT)?;
        // Others may have been invoiced since.
        lines::refresh(tx, id)?;
        Ok(())
    })
}

pub(super) fn back_action(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    for id in ids {
        back(tx, *id)?;
    }
    Ok(Outcome::Done)
}

/// Says when the customer pays what they have held back of all turns of the project. Runs without the rights of the
/// user, who has to be in charge of it.
pub fn release(tx: &mut Tx, job: i64, date: Date) -> Res<usize> {
    tx.sudo(|tx| {
        let own = field("job_id").eq(job).and(field("held_open").gt(0));
        let mut invoices = Vec::new();
        for id in tx.search(MODEL, own)? {
            invoices.extend(tx.link(MODEL, id, "invoice_id")?);
        }
        entry::release(tx, &invoices, date)
    })
}

pub(super) fn release_action(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let Ok(date) = args.date("date") else {
        return Err(refuse("'받을 날'을 적으십시오."));
    };
    let mut count = 0usize;
    for id in ids {
        if !tx.may_record(job::MODEL, *id, Access::Update)? {
            return Err(refuse("책임자만 정할 수 있습니다."));
        }
        count = count.saturating_add(release(tx, *id, date)?);
    }
    if count == 0 {
        return Err(refuse("받을 날을 정할 유보금이 없습니다."));
    }
    Ok(Outcome::Notice(format!(
        "송장 {count}건의 유보금에 받을 날을 적었습니다."
    )))
}

//! What must always be true of the stock. Tests run `invariants` after every step.

use crate::quant::Place;
use crate::{line, lot, moves, quant, reserve, setting, state, steps, transfer, value};
use app_base::product;
use mbase::{Dec, Error, Res};
use mcalc::ledger;
use mkernel::*;
use std::collections::BTreeMap;

/// Looks through all companies and fails with the first thing that is wrong.
pub fn invariants(tx: &mut Tx) -> Res<()> {
    tx.sudo(|tx| {
        lines_explain_quants(tx)?;
        quants_are_possible(tx)?;
        lines_are_reserved(tx)?;
        returns_are_covered(tx)?;
        transfers_follow_lines(tx)?;
        values_follow_moves(tx)
    })
}

fn all(tx: &mut Tx, model: &str) -> Res<Vec<i64>> {
    tx.page(model, &Query::new(Domain::All).order("id").archived())
}

fn wrong(text: &str) -> Error {
    Error::Bug(format!("재고가 맞지 않습니다: {text}"))
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Held {
    quantity: Dec,
    reserved: Dec,
}

type Sums = BTreeMap<Place, Held>;

fn add(sums: &mut Sums, place: Place, done: Dec, reserved: Dec) -> Res<()> {
    let held = sums.entry(place).or_default();
    held.quantity = held.quantity.add(done)?;
    held.reserved = held.reserved.add(reserved)?;
    Ok(())
}

fn same(sums: &Sums, place: &Place, held: Held) -> Res<()> {
    let sum = sums.get(place).copied().unwrap_or_default();
    if sum == held {
        return Ok(());
    }
    Err(wrong(&format!(
        "{place:?}에 {held:?}인데 내역의 합은 {sum:?}입니다."
    )))
}

/// What lies somewhere is what came less what went, and what is set aside there is what open lines set aside.
fn lines_explain_quants(tx: &mut Tx) -> Res<()> {
    let mut sums = Sums::new();
    for line in all(tx, line::MODEL)? {
        let Some(from) = reserve::place_of(tx, line)? else {
            return Err(wrong("상품이나 위치가 없는 내역이 있습니다."));
        };
        let done = tx.dec(line::MODEL, line, "done")?;
        let reserved = tx.dec(line::MODEL, line, "reserved")?;
        let state = tx.text(line::MODEL, line, "move_id.state")?;
        let is_right = if state == "done" {
            done.is_positive() && reserved.is_zero()
        } else {
            state::is_open(&state) && done.is_zero() && reserved.is_positive()
        };
        if !is_right {
            return Err(wrong(&format!(
                "{state} 상태의 내역 {line}: 예약 {reserved}, 처리 {done}"
            )));
        }
        if !tx.flag(line::MODEL, line, "product_id.is_stocked")? {
            continue;
        }
        if tx.flag(line::MODEL, line, "source_id.is_counted")? {
            add(&mut sums, from, done.neg()?, reserved)?;
        }
        let target = tx.link(line::MODEL, line, "target_id")?.unwrap_or(0);
        if tx.flag(line::MODEL, line, "target_id.is_counted")? {
            let to = Place {
                location: target,
                ..from
            };
            add(&mut sums, to, done, Dec::ZERO)?;
        }
    }
    let mut quants = Sums::new();
    for id in all(tx, quant::MODEL)? {
        let place = Place {
            product: tx.link(quant::MODEL, id, "product_id")?.unwrap_or(0),
            location: tx.link(quant::MODEL, id, "location_id")?.unwrap_or(0),
            lot: tx.link(quant::MODEL, id, "lot_id")?,
        };
        let held = Held {
            quantity: tx.dec(quant::MODEL, id, "quantity")?,
            reserved: tx.dec(quant::MODEL, id, "reserved")?,
        };
        if held == Held::default() {
            return Err(wrong(&format!("{place:?}에 빈 재고가 있습니다.")));
        }
        if quants.insert(place, held).is_some() {
            return Err(wrong("같은 곳의 재고가 두 줄입니다."));
        }
    }
    for (place, held) in &quants {
        same(&sums, place, *held)?;
    }
    for place in sums.keys() {
        let held = quants.get(place).copied().unwrap_or_default();
        same(&sums, place, held)?;
    }
    Ok(())
}

fn quants_are_possible(tx: &mut Tx) -> Res<()> {
    let mut serials: BTreeMap<i64, Dec> = BTreeMap::new();
    for id in all(tx, quant::MODEL)? {
        let quantity = tx.dec(quant::MODEL, id, "quantity")?;
        let reserved = tx.dec(quant::MODEL, id, "reserved")?;
        let company = tx.link(quant::MODEL, id, "company_id")?;
        if reserved.is_negative() || reserved > quantity.max(Dec::ZERO) {
            return Err(wrong(&format!("보유 {quantity}, 예약 {reserved}")));
        }
        if quantity.is_negative() && !setting::allows_negative(tx, company)? {
            return Err(wrong("허용하지 않은 마이너스 재고입니다."));
        }
        if !tx.flag(quant::MODEL, id, "location_id.is_counted")? {
            return Err(wrong("바깥 위치에 재고가 있습니다."));
        }
        let product = tx.link(quant::MODEL, id, "product_id")?.unwrap_or(0);
        let tracking = lot::tracking(tx, product)?;
        let lot = tx.link(quant::MODEL, id, "lot_id")?;
        if (tracking == lot::Tracking::None) != lot.is_none() {
            return Err(wrong("추적 방법과 번호가 맞지 않습니다."));
        }
        if let Some(lot) = lot
            && tracking == lot::Tracking::Serial
        {
            let sum = serials.entry(lot).or_insert(Dec::ZERO);
            *sum = sum.add(quantity)?;
            if *sum > Dec::ONE {
                return Err(wrong("한 일련번호가 두 곳에 있습니다."));
            }
        }
    }
    Ok(())
}

/// States follow the quantities, and nobody waits while free goods lie where he takes them from.
fn lines_are_reserved(tx: &mut Tx) -> Res<()> {
    for id in all(tx, moves::MODEL)? {
        let state = tx.text(moves::MODEL, id, "state")?;
        let needed = tx.dec(moves::MODEL, id, "needed")?;
        let reserved = tx.dec(moves::MODEL, id, "reserved")?;
        let done = tx.dec(moves::MODEL, id, "done")?;
        let is_counted = moves::is_counted(tx, id, "source_id")?;
        let expected = if !is_counted || reserved == needed {
            "ready"
        } else if reserved.is_positive() {
            "partial"
        } else {
            "waiting"
        };
        let is_right = match state.as_str() {
            "draft" | "cancelled" => reserved.is_zero() && done.is_zero(),
            "done" => reserved.is_zero() && done.is_positive(),
            open => open == expected && done.is_zero() && reserved <= needed,
        };
        if !is_right {
            return Err(wrong(&format!(
                "{state} 품목 {id}: 필요 {needed}, 예약 {reserved}, 처리 {done}"
            )));
        }
        if state != "waiting" && state != "partial" {
            continue;
        }
        let product = tx.link(moves::MODEL, id, "product_id")?.unwrap_or(0);
        let source = tx.link(moves::MODEL, id, "source_id")?.unwrap_or(0);
        for row in quant::rows_under(tx, product, source)? {
            if row.free()?.is_positive() {
                return Err(wrong(&format!(
                    "품목 {id}이 기다리는데 가용 재고가 있습니다."
                )));
            }
        }
    }
    Ok(())
}

/// All that went back of a line went before.
fn returns_are_covered(tx: &mut Tx) -> Res<()> {
    for id in tx.search(moves::MODEL, field("return_ids").is_set())? {
        let went = tx.dec(moves::MODEL, id, "done")?;
        let backs = tx.links(moves::MODEL, id, "return_ids")?;
        let back = tx.sum(moves::MODEL, &backs, "done")?;
        if back > went {
            return Err(wrong(&format!(
                "품목 {id}은 {went}인데 반품이 {back}입니다."
            )));
        }
    }
    Ok(())
}

fn transfers_follow_lines(tx: &mut Tx) -> Res<()> {
    for id in all(tx, transfer::MODEL)? {
        let state = tx.text(transfer::MODEL, id, "state")?;
        let expected = steps::state_of(tx, id)?.map(|state| ledger::code(state).to_string());
        // A draft may still be empty, and an empty one may be cancelled.
        let is_empty = expected.is_none() && (state == "draft" || state == "cancelled");
        if !is_empty && expected.as_deref() != Some(state.as_str()) {
            return Err(wrong(&format!(
                "입출고 {id}의 상태는 {state}인데 품목으로는 {expected:?}입니다."
            )));
        }
        let mut open = 0usize;
        let mut done = 0usize;
        for line in tx.links(transfer::MODEL, id, "move_ids")? {
            let state = tx.text(moves::MODEL, line, "state")?;
            if state::is_open(&state) {
                open = open.saturating_add(1);
            } else if state == "done" {
                done = done.saturating_add(1);
            }
        }
        if open > 0 && done > 0 {
            return Err(wrong(&format!("입출고 {id}이 일부만 끝났습니다.")));
        }
    }
    Ok(())
}

/// Every line that crosses the border of a company has one entry, and the entries of a product add up to what they
/// say is left, which is what lies there.
fn values_follow_moves(tx: &mut Tx) -> Res<()> {
    for id in all(tx, moves::MODEL)? {
        let entries = tx.links(moves::MODEL, id, "value_ids")?;
        let crosses =
            moves::is_counted(tx, id, "source_id")? != moves::is_counted(tx, id, "target_id")?;
        let is_done = tx.text(moves::MODEL, id, "state")? == "done";
        let expected = usize::from(crosses && is_done);
        if entries.len() != expected {
            return Err(wrong(&format!(
                "품목 {id}의 금액 내역이 {expected}건이어야 하는데 {}건입니다.",
                entries.len()
            )));
        }
        let quantity = tx.sum(value::MODEL, &entries, "quantity")?.abs()?;
        if expected == 1 && quantity != tx.dec(moves::MODEL, id, "done")? {
            return Err(wrong(&format!("품목 {id}의 금액 내역 수량이 다릅니다.")));
        }
    }
    let mut sums: BTreeMap<(i64, i64), (Dec, Dec)> = BTreeMap::new();
    for id in all(tx, value::MODEL)? {
        let product = tx.link(value::MODEL, id, "product_id")?.unwrap_or(0);
        let company = tx.link(value::MODEL, id, "company_id")?.unwrap_or(0);
        let sum = sums
            .entry((product, company))
            .or_insert((Dec::ZERO, Dec::ZERO));
        *sum = (
            sum.0.add(tx.dec(value::MODEL, id, "quantity")?)?,
            sum.1.add(tx.dec(value::MODEL, id, "total")?)?,
        );
        let after = (
            tx.dec(value::MODEL, id, "quantity_after")?,
            tx.dec(value::MODEL, id, "value_after")?,
        );
        if *sum != after {
            return Err(wrong(&format!(
                "금액 내역 {id}의 잔액 {after:?}가 합 {sum:?}과 다릅니다."
            )));
        }
        if after.0.is_zero() && !after.1.is_zero() {
            return Err(wrong(&format!(
                "금액 내역 {id}: 수량 없이 금액이 남았습니다."
            )));
        }
    }
    let mut there: BTreeMap<(i64, i64), Dec> = BTreeMap::new();
    for id in all(tx, quant::MODEL)? {
        let product = tx.link(quant::MODEL, id, "product_id")?.unwrap_or(0);
        let company = tx.link(quant::MODEL, id, "company_id")?.unwrap_or(0);
        let sum = there.entry((product, company)).or_insert(Dec::ZERO);
        *sum = sum.add(tx.dec(quant::MODEL, id, "quantity")?)?;
    }
    for (key, (quantity, _)) in &sums {
        let there = there.remove(key).unwrap_or(Dec::ZERO);
        if there != *quantity {
            let name = tx.label(product::MODEL, key.0)?;
            return Err(wrong(&format!(
                "'{name}'의 금액 내역 수량은 {quantity}, 재고는 {there}입니다."
            )));
        }
    }
    match there.iter().find(|(_, quantity)| !quantity.is_zero()) {
        Some((key, _)) => Err(wrong(&format!("상품 {}에 금액 내역이 없습니다.", key.0))),
        None => Ok(()),
    }
}

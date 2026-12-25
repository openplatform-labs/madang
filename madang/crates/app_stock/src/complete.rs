//! Completing a transfer, as a whole or in part.

use crate::quant::{self, Place};
use crate::{
    line, lot, moves, must, pick, refuse, release, reserve, returns, state, steps, transfer, value,
};
use mbase::{Date, Dec, Res};
use mcalc::ledger::State;
use mkernel::*;
use std::collections::BTreeSet;

/// What really went for one line.
#[derive(Debug, Clone)]
pub struct Entry {
    pub move_id: i64,
    /// In the unit in which the product is counted.
    pub quantity: Dec,
    /// Lots or serial numbers with their quantities. Empty: those that were set aside.
    pub lots: Vec<(String, Dec)>,
}

/// What happens to what didn't go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rest {
    /// It stays planned, in a transfer of its own.
    Later,
    /// It isn't wanted any more.
    Drop,
}

/// Completes a transfer with everything that it plans. Goods that are missing are named in the error.
pub fn complete(tx: &mut Tx, transfer: i64, date: Date) -> Res<()> {
    let entries = planned(tx, transfer)?;
    complete_with(tx, transfer, &entries, Rest::Later, date)?;
    Ok(())
}

/// The entries that say that everything goes as planned.
pub fn planned(tx: &mut Tx, transfer: i64) -> Res<Vec<Entry>> {
    tx.sudo(|tx| {
        let mut entries = Vec::new();
        for id in moves::of(tx, transfer, &state::UNFINISHED)? {
            entries.push(Entry {
                move_id: id,
                quantity: tx.dec(moves::MODEL, id, "needed")?,
                lots: lots_sent(tx, id)?,
            });
        }
        Ok(entries)
    })
}

/// Completes a transfer with what really went. A line without an entry didn't go. The result is the transfer that
/// keeps the rest, if there is one.
pub fn complete_with(
    tx: &mut Tx,
    transfer: i64,
    entries: &[Entry],
    rest: Rest,
    date: Date,
) -> Res<Option<i64>> {
    crate::work(tx, |tx| {
        let state = tx.text(transfer::MODEL, transfer, "state")?;
        if state == "draft" {
            steps::confirm(tx, transfer)?;
        } else if !state::is_open(&state) {
            return Err(refuse("이미 끝난 입출고입니다."));
        }
        if date > tx.today() {
            return Err(refuse("'완료일'은 오늘보다 늦을 수 없습니다."));
        }
        let open = moves::of(tx, transfer, &state::OPEN)?;
        if entries.iter().any(|entry| !open.contains(&entry.move_id)) {
            return Err(refuse("이 입출고에서 처리할 품목이 아닙니다."));
        }
        let mut gone = Vec::new();
        let mut left = Vec::new();
        let mut short = Vec::new();
        for id in &open {
            let entry = entries.iter().find(|entry| entry.move_id == *id);
            let quantity = entry.map_or(Dec::ZERO, |entry| entry.quantity);
            if quantity.is_negative() {
                return Err(refuse("'수량'은 0보다 작을 수 없습니다."));
            }
            let missing = tx.dec(moves::MODEL, *id, "needed")?.sub(quantity)?;
            if missing.is_positive() {
                left.push((*id, missing));
            }
            if let Some(entry) = entry
                && quantity.is_positive()
            {
                let goods = pick::goods(tx, *id, quantity, &entry.lots, &mut short)?;
                carry(tx, *id, &goods, date)?;
                gone.push(*id);
            }
        }
        if !short.is_empty() {
            return Err(refuse(&short.join(" ")));
        }
        if gone.is_empty() {
            return Err(refuse("처리한 수량이 없습니다. '수량'을 적으십시오."));
        }
        // Before anything looks for goods again, or it would look for these lines too.
        for id in &gone {
            finish(tx, *id, date)?;
            returns::check_back(tx, *id)?;
        }
        let later = match rest {
            Rest::Later => split(tx, transfer, &left)?,
            Rest::Drop => {
                drop_rest(tx, &left, &gone)?;
                None
            }
        };
        end(tx, transfer, date)?;
        let products = products(tx, &open)?;
        reserve::settle(tx, &products, later.into_iter().collect())?;
        Ok(later)
    })
}

/// Books a line whose goods have been moved.
pub(crate) fn finish(tx: &mut Tx, id: i64, date: Date) -> Res<()> {
    tx.set(moves::MODEL, id, "done_date", date)?;
    state::put(tx, moves::MODEL, id, State::Done)?;
    value::enter(tx, id, date)
}

/// The transfer of lines that are finished.
pub(crate) fn end(tx: &mut Tx, transfer: i64, date: Date) -> Res<()> {
    tx.set(transfer::MODEL, transfer, "done_date", date)?;
    state::put(tx, transfer::MODEL, transfer, State::Done)
}

/// Moves the goods and notes from where and which they were. Reservations that lose their goods are freed; the caller
/// settles the products afterwards.
pub(crate) fn carry(tx: &mut Tx, id: i64, goods: &pick::Goods, date: Date) -> Res<()> {
    release::all(tx, id)?;
    let is_from_stock = moves::is_counted(tx, id, "source_id")?;
    let is_to_stock = moves::is_counted(tx, id, "target_id")?;
    let target = must(tx.link(moves::MODEL, id, "target_id")?, "도착 위치")?;
    for (place, quantity) in goods {
        let vals = vals! {
            "move_id" => id,
            "product_id" => place.product,
            "lot_id" => place.lot,
            "source_id" => place.location,
            "target_id" => target,
            "done" => *quantity,
            "date" => date,
        };
        tx.create(line::MODEL, vals)?;
        if is_from_stock {
            quant::shift(tx, *place, quantity.neg()?, date)?;
            let left = quant::row_at(tx, *place)?.quantity;
            release::yield_at(tx, *place, left)?;
        }
        if is_to_stock {
            let place = Place {
                location: target,
                ..*place
            };
            quant::shift(tx, place, *quantity, date)?;
            check_serial(tx, place)?;
        }
    }
    Ok(())
}

/// A serial number is one piece, so it can't lie at two places.
fn check_serial(tx: &mut Tx, place: Place) -> Res<()> {
    let Some(lot) = place.lot else {
        return Ok(());
    };
    if lot::tracking(tx, place.product)? != lot::Tracking::Serial {
        return Ok(());
    }
    if tx.dec(lot::MODEL, lot, "quantity")? > Dec::ONE {
        let name = tx.label(lot::MODEL, lot)?;
        return Err(refuse(&format!(
            "일련번호 '{name}'은(는) 이미 재고에 있습니다."
        )));
    }
    Ok(())
}

/// Plans what is left as a transfer of its own. The lines keep whatever other modules have noted at them.
fn split(tx: &mut Tx, transfer: i64, left: &[(i64, Dec)]) -> Res<Option<i64>> {
    if left.is_empty() {
        return Ok(None);
    }
    let vals = vals! { "backorder_of_id" => transfer };
    let later = transfer::copy(tx, transfer, vals)?;
    state::put(tx, transfer::MODEL, later, State::Waiting)?;
    let mut new = Vec::new();
    for (id, missing) in left {
        let done = tx.dec(moves::MODEL, *id, "done")?;
        if done.is_zero() {
            tx.set(moves::MODEL, *id, "transfer_id", later)?;
            continue;
        }
        let vals = vals! { "transfer_id" => later, "quantity" => *missing };
        let copy = tx.carry_on(moves::MODEL, *id, vals)?;
        let unit = tx.link(moves::MODEL, *id, "product_unit_id")?;
        tx.write(
            moves::MODEL,
            &[copy],
            vals! { "unit_id" => unit, "quantity" => *missing },
        )?;
        moves::put_needed(tx, *id, done)?;
        new.push(copy);
    }
    steps::confirm_moves(tx, &new)?;
    Ok(Some(later))
}

/// Lines of which nothing went are cancelled. The others keep what was needed, so that one sees what is missing.
fn drop_rest(tx: &mut Tx, left: &[(i64, Dec)], gone: &[i64]) -> Res<()> {
    for (id, _) in left {
        if !gone.contains(id) {
            release::all(tx, *id)?;
            state::put(tx, moves::MODEL, *id, State::Cancelled)?;
        }
    }
    Ok(())
}

fn products(tx: &mut Tx, ids: &[i64]) -> Res<BTreeSet<i64>> {
    let mut products = BTreeSet::new();
    for id in ids {
        products.extend(tx.link(moves::MODEL, *id, "product_id")?);
    }
    Ok(products)
}

/// The lots that a customer got and now sends back.
pub(crate) fn lots_sent(tx: &mut Tx, id: i64) -> Res<Vec<(String, Dec)>> {
    let mut lots = Vec::new();
    if moves::is_counted(tx, id, "source_id")? {
        return Ok(lots);
    }
    let Some(first) = tx.link(moves::MODEL, id, "return_of_id")? else {
        return Ok(lots);
    };
    let mut left = tx.dec(moves::MODEL, id, "needed")?;
    let mut lines = tx.links(moves::MODEL, first, "line_ids")?;
    lines.sort();
    for line in lines {
        let Some(lot) = tx.link(line::MODEL, line, "lot_id")? else {
            continue;
        };
        let back = field("lot_id")
            .eq(lot)
            .and(field("move_id.return_of_id").eq(first));
        let back = tx.search(line::MODEL, back)?;
        let sent = tx.dec(line::MODEL, line, "done")?;
        let part = sent.sub(tx.sum(line::MODEL, &back, "done")?)?.min(left);
        if part.is_positive() {
            lots.push((tx.label(lot::MODEL, lot)?, part));
            left = left.sub(part)?;
        }
    }
    Ok(lots)
}

//! Setting goods aside. After every step this holds: no open line lacks goods while free ones lie where it takes them
//! from. Those whose date comes first are served first, with the goods that came first.

use crate::quant::{self, Place};
use crate::{line, moves, release, state, steps};
use mbase::{Dec, Res};
use mcalc::ledger::State;
use mkernel::*;
use std::collections::BTreeSet;

/// Looks again for the goods of all open lines that want one of the products of `ids`.
pub(crate) fn settle_for(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let mut products = BTreeSet::new();
    let mut transfers = BTreeSet::new();
    for id in ids {
        products.extend(tx.link(moves::MODEL, *id, "product_id")?);
        transfers.extend(tx.link(moves::MODEL, *id, "transfer_id")?);
    }
    settle(tx, &products, transfers)
}

/// Looks for the goods of all open lines that want these products, and sets the states of their transfers and of the
/// given ones.
pub(crate) fn settle(
    tx: &mut Tx,
    products: &BTreeSet<i64>,
    mut transfers: BTreeSet<i64>,
) -> Res<()> {
    for product in products {
        let open = field("product_id")
            .eq(*product)
            .and(field("state").is_in(state::OPEN));
        for id in tx.page(moves::MODEL, &Query::new(open).order("date, id"))? {
            if serve(tx, id, *product)? {
                transfers.extend(tx.link(moves::MODEL, id, "transfer_id")?);
            }
        }
    }
    for transfer in transfers {
        steps::refresh(tx, transfer)?;
    }
    Ok(())
}

/// Whether the state of the line has changed.
fn serve(tx: &mut Tx, id: i64, product: i64) -> Res<bool> {
    let needed = tx.dec(moves::MODEL, id, "needed")?;
    let state = if moves::is_counted(tx, id, "source_id")? {
        let mut reserved = tx.dec(moves::MODEL, id, "reserved")?;
        if reserved > needed {
            release::part(tx, id, reserved.sub(needed)?)?;
            reserved = needed;
        }
        if reserved < needed {
            reserved = reserved.add(fill(tx, id, product, needed.sub(reserved)?)?)?;
        }
        if reserved == needed {
            State::Ready
        } else if reserved.is_positive() {
            State::Partial
        } else {
            State::Waiting
        }
    } else {
        State::Ready
    };
    let before = tx.text(moves::MODEL, id, "state")?;
    state::put(tx, moves::MODEL, id, state)?;
    Ok(tx.text(moves::MODEL, id, "state")? != before)
}

/// Sets aside up to this quantity of what is free, and says how much it was.
fn fill(tx: &mut Tx, id: i64, product: i64, missing: Dec) -> Res<Dec> {
    let Some(source) = tx.link(moves::MODEL, id, "source_id")? else {
        return Ok(Dec::ZERO);
    };
    let mut rows = quant::rows_under(tx, product, source)?;
    let known = lots_before(tx, id)?;
    if !known.is_empty() {
        // Whoever sends goods back sends those that came.
        rows.sort_by_key(|row| !row.place.lot.is_some_and(|lot| known.contains(&lot)));
    }
    let mut left = missing;
    for row in rows {
        let free = row.free()?;
        if !left.is_positive() {
            break;
        }
        if free.is_positive() {
            let part = left.min(free);
            set_aside(tx, id, row.place, part)?;
            left = left.sub(part)?;
        }
    }
    missing.sub(left)
}

/// The lots of the line that this one sends back.
fn lots_before(tx: &mut Tx, id: i64) -> Res<BTreeSet<i64>> {
    let mut lots = BTreeSet::new();
    if let Some(first) = tx.link(moves::MODEL, id, "return_of_id")? {
        for line in tx.links(moves::MODEL, first, "line_ids")? {
            lots.extend(tx.link(line::MODEL, line, "lot_id")?);
        }
    }
    Ok(lots)
}

pub(crate) fn set_aside(tx: &mut Tx, id: i64, place: Place, quantity: Dec) -> Res<()> {
    quant::reserve(tx, place, quantity)?;
    for line in tx.links(moves::MODEL, id, "line_ids")? {
        if place_of(tx, line)? == Some(place) {
            let reserved = tx.dec(line::MODEL, line, "reserved")?.add(quantity)?;
            return tx.set(line::MODEL, line, "reserved", reserved);
        }
    }
    let vals = vals! {
        "move_id" => id,
        "product_id" => place.product,
        "lot_id" => place.lot,
        "source_id" => place.location,
        "target_id" => tx.link(moves::MODEL, id, "target_id")?,
        "reserved" => quantity,
    };
    tx.create(line::MODEL, vals)?;
    Ok(())
}

/// Where a reservation takes its goods from.
pub(crate) fn place_of(tx: &mut Tx, line: i64) -> Res<Option<Place>> {
    let product = tx.link(line::MODEL, line, "product_id")?;
    let location = tx.link(line::MODEL, line, "source_id")?;
    let lot = tx.link(line::MODEL, line, "lot_id")?;
    let place = product.zip(location).map(|(product, location)| Place {
        product,
        location,
        lot,
    });
    Ok(place)
}

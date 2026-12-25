//! Freeing what is set aside, and taking it for somebody else.

use crate::quant::{self, Place};
use crate::reserve::{place_of, set_aside, settle_for};
use crate::{line, moves};
use mbase::{Dec, Res};
use mkernel::*;

/// Frees everything that is set aside for an open line.
pub(crate) fn all(tx: &mut Tx, id: i64) -> Res<()> {
    let lines = tx.links(moves::MODEL, id, "line_ids")?;
    for line in &lines {
        let reserved = tx.dec(line::MODEL, *line, "reserved")?;
        if let Some(place) = place_of(tx, *line)? {
            quant::reserve(tx, place, reserved.neg()?)?;
        }
    }
    tx.delete(line::MODEL, &lines)
}

/// Frees a part, the goods that came last first.
pub(crate) fn part(tx: &mut Tx, id: i64, quantity: Dec) -> Res<()> {
    let mut left = quantity;
    let lines = tx.links(moves::MODEL, id, "line_ids")?;
    for line in lines.into_iter().rev() {
        if !left.is_positive() {
            break;
        }
        left = left.sub(free_line(tx, line, left)?)?;
    }
    Ok(())
}

/// Frees up to this quantity of one reservation, and says how much it was.
fn free_line(tx: &mut Tx, line: i64, most: Dec) -> Res<Dec> {
    let reserved = tx.dec(line::MODEL, line, "reserved")?;
    let part = reserved.min(most);
    if let Some(place) = place_of(tx, line)? {
        quant::reserve(tx, place, part.neg()?)?;
    }
    if part == reserved {
        tx.delete(line::MODEL, &[line])?;
    } else {
        tx.set(line::MODEL, line, "reserved", reserved.sub(part)?)?;
    }
    Ok(part)
}

/// Frees reservations at a place until no more is set aside than `most`. Whoever goes last by date gives first. The
/// caller settles the product afterwards.
pub(crate) fn yield_at(tx: &mut Tx, place: Place, most: Dec) -> Res<()> {
    let most = most.max(Dec::ZERO);
    let mut over = quant::row_at(tx, place)?.reserved.sub(most)?;
    if !over.is_positive() {
        return Ok(());
    }
    for line in reservations(tx, place, None)? {
        if !over.is_positive() {
            break;
        }
        over = over.sub(free_line(tx, line, over)?)?;
    }
    Ok(())
}

/// The reservations at a place, those with the latest date first, without those of one line.
fn reservations(tx: &mut Tx, place: Place, without: Option<i64>) -> Res<Vec<i64>> {
    let lot = match place.lot {
        Some(lot) => field("lot_id").eq(lot),
        None => field("lot_id").is_empty(),
    };
    let mut here = field("product_id")
        .eq(place.product)
        .and(field("source_id").eq(place.location))
        .and(lot)
        .and(field("reserved").gt(Dec::ZERO));
    if let Some(own) = without {
        here = here.and(field("move_id").ne(own));
    }
    let query = Query::new(here).order("move_id.date desc, move_id desc, id desc");
    tx.page(line::MODEL, &query)
}

/// Takes for this line what others have set aside. Says whether there was anything.
pub(crate) fn claim(tx: &mut Tx, id: i64) -> Res<bool> {
    let product = tx.link(moves::MODEL, id, "product_id")?;
    let source = tx.link(moves::MODEL, id, "source_id")?;
    let (Some(product), Some(source)) = (product, source) else {
        return Ok(false);
    };
    let needed = tx.dec(moves::MODEL, id, "needed")?;
    let mut left = needed.sub(tx.dec(moves::MODEL, id, "reserved")?)?;
    let mut found = false;
    for row in quant::rows_under(tx, product, source)? {
        for line in reservations(tx, row.place, Some(id))? {
            if !left.is_positive() {
                break;
            }
            let part = free_line(tx, line, left)?;
            set_aside(tx, id, row.place, part)?;
            left = left.sub(part)?;
            found = true;
        }
    }
    settle_for(tx, &[id])?;
    Ok(found)
}

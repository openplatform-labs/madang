//! The rows of the dialogs in which somebody writes down what went: one for each line of the transfer, or one for each
//! lot of it.

use super::is_tracked;
use crate::{complete, line, lot, moves, must, quant, state};
use app_base::product;
use mbase::{Dec, Res};
use mkernel::*;
use mui::AskedRow;

/// More lots of one product aren't listed. The others are found by typing or scanning their number.
const MAX_LOTS: usize = 12;
/// Up to so many pieces with serial numbers have a row each.
const MAX_PIECES: i32 = 40;

struct Goods {
    id: i64,
    product: i64,
    needed: Dec,
    codes: Vec<String>,
}

/// What was set aside, or everything that is expected.
pub(crate) fn rows(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Vals> {
    let mut rows = Vec::new();
    if let [id] = ids {
        for id in moves::of(tx, *id, &state::OPEN)? {
            let product = must(tx.link(moves::MODEL, id, "product_id")?, "상품")?;
            let goods = Goods {
                id,
                product,
                needed: tx.dec(moves::MODEL, id, "needed")?,
                codes: codes(tx, product, None)?,
            };
            let is_arriving = !moves::is_counted(tx, id, "source_id")?;
            let found = match (is_tracked(tx, id)?, is_arriving) {
                (false, _) => vec![plain(tx, &goods, is_arriving)?],
                (true, true) => arriving(tx, &goods)?,
                (true, false) => leaving(tx, &goods)?,
            };
            rows.extend(found.into_iter().map(|row| row.cmd()));
        }
    }
    Ok(vals! { "moves" => rows, "date" => tx.today(), "rest" => "later" })
}

/// What a barcode scanner reads on these goods.
pub(crate) fn codes(tx: &mut Tx, product: i64, lot: Option<i64>) -> Res<Vec<String>> {
    let mut codes = Vec::new();
    if let Some(lot) = lot {
        codes.push(tx.label(lot::MODEL, lot)?);
    }
    for field in ["barcode", "code"] {
        codes.push(tx.text(product::MODEL, product, field)?);
    }
    codes.retain(|code| !code.is_empty());
    Ok(codes)
}

/// Goods of which only the quantity counts.
fn plain(tx: &mut Tx, goods: &Goods, is_arriving: bool) -> Res<AskedRow> {
    let quantity = if is_arriving {
        goods.needed
    } else {
        tx.dec(moves::MODEL, goods.id, "reserved")?
    };
    let cells = vals! { "product" => title(tx, goods, "")?, "quantity" => some(quantity) };
    let row = AskedRow::new(goods.id, cells).codes(&goods.codes);
    Ok(row.locks(&["lots"]).whole())
}

/// The numbers are still to be written down: one row for each piece with a serial number, else one for all, which can
/// be split. What a customer brings back is known.
fn arriving(tx: &mut Tx, goods: &Goods) -> Res<Vec<AskedRow>> {
    let is_serial = lot::tracking(tx, goods.product)? == lot::Tracking::Serial;
    let mut parts = complete::lots_sent(tx, goods.id)?;
    let mut left = goods.needed;
    for (_, part) in &parts {
        left = left.sub(*part)?;
    }
    if is_serial && left <= Dec::from(MAX_PIECES) {
        while left >= Dec::ONE {
            parts.push((String::new(), Dec::ONE));
            left = left.sub(Dec::ONE)?;
        }
    }
    if left.is_positive() {
        parts.push((String::new(), left));
    }
    let count = parts.len();
    let mut rows = Vec::new();
    for (number, (lot, quantity)) in parts.into_iter().enumerate() {
        let is_piece = is_serial && quantity == Dec::ONE;
        let of = if is_piece && count > 1 {
            format!(" 중 {}번째", number.saturating_add(1))
        } else {
            String::new()
        };
        let mut codes = goods.codes.clone();
        if !lot.is_empty() {
            codes.push(lot.clone());
        }
        let product = title(tx, goods, &of)?;
        let cells = vals! { "product" => product, "lots" => lot, "quantity" => quantity };
        let row = AskedRow::new(goods.id, cells).codes(&codes);
        rows.push(if is_piece {
            row.locks(&["quantity"]).single().whole()
        } else {
            row
        });
    }
    Ok(rows)
}

struct Shelf {
    lot: i64,
    there: Dec,
    /// What is set aside for this line.
    own: Dec,
}

/// One row for each lot that lies there, those that are set aside first. A number that isn't listed goes to the last row.
fn leaving(tx: &mut Tx, goods: &Goods) -> Res<Vec<AskedRow>> {
    let is_serial = lot::tracking(tx, goods.product)? == lot::Tracking::Serial;
    let mut shelves = shelves(tx, goods)?;
    shelves.sort_by_key(|shelf| shelf.own.is_zero());
    let own = shelves.iter().filter(|shelf| !shelf.own.is_zero()).count();
    let is_all = shelves.len() <= MAX_LOTS.max(own);
    shelves.truncate(MAX_LOTS.max(own));
    let mut named = Dec::ZERO;
    let mut rows = Vec::new();
    for shelf in &shelves {
        named = named.add(shelf.own)?;
        let cells = vals! {
            "product" => title(tx, goods, "")?,
            "lots" => tx.label(lot::MODEL, shelf.lot)?,
            "there" => shelf.there,
            "quantity" => some(shelf.own),
        };
        let mut codes = codes(tx, goods.product, Some(shelf.lot))?;
        // The goods themselves lead to what is set aside, or to the first lot if nothing is.
        if shelf.own.is_zero() && !rows.is_empty() {
            codes.truncate(1);
        }
        let row = AskedRow::new(goods.id, cells).codes(&codes);
        let row = row.locks(&["lots"]).whole();
        rows.push(if is_serial { row.single() } else { row });
    }
    let nameless = tx.dec(moves::MODEL, goods.id, "reserved")?.sub(named)?;
    if !is_all || nameless.is_positive() || rows.is_empty() {
        let cells = vals! { "product" => title(tx, goods, "")?, "quantity" => some(nameless) };
        let codes = if rows.is_empty() {
            goods.codes.clone()
        } else {
            Vec::new()
        };
        rows.push(AskedRow::new(goods.id, cells).codes(&codes));
    }
    Ok(rows)
}

fn shelves(tx: &mut Tx, goods: &Goods) -> Res<Vec<Shelf>> {
    let mut shelves: Vec<Shelf> = Vec::new();
    let source = must(tx.link(moves::MODEL, goods.id, "source_id")?, "출발 위치")?;
    for row in quant::rows_under(tx, goods.product, source)? {
        let Some(lot) = row.place.lot else {
            continue;
        };
        match shelves.iter_mut().find(|shelf| shelf.lot == lot) {
            Some(shelf) => shelf.there = shelf.there.add(row.quantity)?,
            None => shelves.push(Shelf {
                lot,
                there: row.quantity,
                own: Dec::ZERO,
            }),
        }
    }
    for line in tx.links(moves::MODEL, goods.id, "line_ids")? {
        let lot = tx.link(line::MODEL, line, "lot_id")?;
        let reserved = tx.dec(line::MODEL, line, "reserved")?;
        if let Some(shelf) = shelves.iter_mut().find(|shelf| Some(shelf.lot) == lot) {
            shelf.own = shelf.own.add(reserved)?;
        }
    }
    shelves.retain(|shelf| shelf.there.is_positive());
    Ok(shelves)
}

/// A zero would only have to be typed over.
fn some(quantity: Dec) -> Value {
    if quantity.is_positive() {
        Value::Dec(quantity)
    } else {
        Value::Null
    }
}

/// The product with what is needed, also in the unit of the line if that is another one.
fn title(tx: &mut Tx, goods: &Goods, of: &str) -> Res<String> {
    let product = tx.link_label(moves::MODEL, goods.id, "product_id")?;
    let unit = tx.link_label(moves::MODEL, goods.id, "product_unit_id")?;
    let own = tx.link_label(moves::MODEL, goods.id, "unit_id")?;
    let needed = goods.needed.shown();
    if own == unit {
        return Ok(format!("{product} ({needed} {unit}{of})"));
    }
    let quantity = tx.dec(moves::MODEL, goods.id, "quantity")?.shown();
    Ok(format!(
        "{product} ({needed} {unit}{of} = {quantity} {own})"
    ))
}

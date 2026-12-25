//! Which goods go when a line is done: from which place, and which lots.

use crate::lot::Tracking;
use crate::quant::{self, Place};
use crate::reserve::place_of;
use crate::{line, lot, moves, must, refuse, release, setting};
use app_base::product;
use mbase::{Dec, Res};
use mkernel::*;
use std::collections::BTreeMap;

/// Goods that are taken, by the place they come from.
pub(crate) type Goods = BTreeMap<Place, Dec>;

/// The goods for `quantity` of the line. `lots` may name them. What the line had set aside is freed and taken first,
/// then what is free, then what is set aside for others, since goods that are in hand can be sent. If there is less,
/// what is missing is added to `short`, to be told all at once.
pub(crate) fn goods(
    tx: &mut Tx,
    id: i64,
    quantity: Dec,
    lots: &[(String, Dec)],
    short: &mut Vec<String>,
) -> Res<Goods> {
    let product = must(tx.link(moves::MODEL, id, "product_id")?, "상품")?;
    let source = must(tx.link(moves::MODEL, id, "source_id")?, "출발 위치")?;
    let is_from_stock = moves::is_counted(tx, id, "source_id")?;
    let lots = named_lots(tx, id, product, quantity, lots, is_from_stock)?;
    if !is_from_stock {
        let mut goods = Goods::new();
        for (lot, part) in lots {
            let place = Place {
                product,
                location: source,
                lot,
            };
            add(&mut goods, place, part)?;
        }
        return Ok(goods);
    }
    let mut shelves = shelves(tx, id, product, source)?;
    let mut goods = Goods::new();
    for (lot, part) in lots {
        let missing = take(&mut shelves, lot, part, &mut goods)?;
        if !missing.is_positive() {
            continue;
        }
        let company = tx.link(moves::MODEL, id, "company_id")?;
        if lot.is_none()
            && lot::tracking(tx, product)? == Tracking::None
            && setting::allows_negative(tx, company)?
        {
            let place = Place {
                product,
                location: source,
                lot: None,
            };
            add(&mut goods, place, missing)?;
        } else {
            short.push(shortage(tx, product, lot, part, missing)?);
        }
    }
    Ok(goods)
}

/// The lots by id with their quantities. Without any, there is one part of no particular lot.
fn named_lots(
    tx: &mut Tx,
    id: i64,
    product: i64,
    quantity: Dec,
    lots: &[(String, Dec)],
    is_from_stock: bool,
) -> Res<Vec<(Option<i64>, Dec)>> {
    let tracking = lot::tracking(tx, product)?;
    let name = tx.text(product::MODEL, product, "full_name")?;
    if tracking == Tracking::Serial && quantity.round_digits(0)? != quantity {
        return Err(refuse(&format!("'{name}'의 수량은 정수여야 합니다.")));
    }
    if tracking == Tracking::None && !lots.is_empty() {
        return Err(refuse(&format!(
            "'{name}'은(는) 로트·일련번호로 관리하지 않는 상품입니다."
        )));
    }
    if lots.is_empty() {
        if tracking != Tracking::None && !is_from_stock {
            return Err(refuse(&format!("'{name}'의 로트·일련번호를 적으십시오.")));
        }
        return Ok(vec![(None, quantity)]);
    }
    let company = must(tx.link(moves::MODEL, id, "company_id")?, "회사")?;
    let mut sum = Dec::ZERO;
    let mut found = Vec::new();
    for (lot, part) in lots {
        if !part.is_positive() || (tracking == Tracking::Serial && *part != Dec::ONE) {
            return Err(refuse(&format!("'{name}' {lot}의 수량이 잘못되었습니다.")));
        }
        sum = sum.add(*part)?;
        let known = if is_from_stock {
            let known = lot::find(tx, product, company, lot)?;
            known.ok_or_else(|| refuse(&format!("'{name}'에는 '{lot}' 번호가 없습니다.")))?
        } else {
            lot::find_or_create(tx, product, company, lot)?
        };
        if found.iter().any(|(other, _)| *other == Some(known)) {
            return Err(refuse(&format!("'{name}'의 '{lot}'이(가) 두 번 있습니다.")));
        }
        found.push((Some(known), *part));
    }
    if sum != quantity {
        return Err(refuse(&format!(
            "'{name}'의 로트 수량을 더하면 {}인데 수량은 {}입니다.",
            sum.shown(),
            quantity.shown()
        )));
    }
    Ok(found)
}

struct Shelf {
    place: Place,
    left: Dec,
    /// What nobody has set aside, with what this line had.
    free: Dec,
    /// What this line had set aside.
    own: Dec,
}

#[derive(Debug, Clone, Copy)]
enum Stage {
    Own,
    Free,
    All,
}

/// What lies at the source, after what the line has set aside is freed.
fn shelves(tx: &mut Tx, id: i64, product: i64, source: i64) -> Res<Vec<Shelf>> {
    let mut own = Goods::new();
    for line in tx.links(moves::MODEL, id, "line_ids")? {
        if let Some(place) = place_of(tx, line)? {
            let reserved = tx.dec(line::MODEL, line, "reserved")?;
            add(&mut own, place, reserved)?;
        }
    }
    release::all(tx, id)?;
    let mut shelves = Vec::new();
    for row in quant::rows_under(tx, product, source)? {
        shelves.push(Shelf {
            place: row.place,
            left: row.quantity.max(Dec::ZERO),
            free: row.free()?.max(Dec::ZERO),
            own: own.get(&row.place).copied().unwrap_or(Dec::ZERO),
        });
    }
    Ok(shelves)
}

/// Takes up to `quantity` from the shelves, of any lot if none is given, and says how much is missing.
fn take(shelves: &mut [Shelf], lot: Option<i64>, quantity: Dec, goods: &mut Goods) -> Res<Dec> {
    let mut missing = quantity;
    for stage in [Stage::Own, Stage::Free, Stage::All] {
        for shelf in shelves.iter_mut() {
            if lot.is_some() && shelf.place.lot != lot {
                continue;
            }
            let most = match stage {
                Stage::Own => shelf.own.min(shelf.left),
                Stage::Free => shelf.free,
                Stage::All => shelf.left,
            };
            let part = most.min(missing);
            if part.is_positive() {
                shelf.left = shelf.left.sub(part)?;
                shelf.free = shelf.free.sub(part)?.max(Dec::ZERO);
                shelf.own = shelf.own.sub(part)?.max(Dec::ZERO);
                missing = missing.sub(part)?;
                add(goods, shelf.place, part)?;
            }
        }
    }
    Ok(missing)
}

fn add(goods: &mut Goods, place: Place, quantity: Dec) -> Res<()> {
    let sum = goods.entry(place).or_insert(Dec::ZERO);
    *sum = sum.add(quantity)?;
    Ok(())
}

fn shortage(tx: &mut Tx, product: i64, lot: Option<i64>, wanted: Dec, missing: Dec) -> Res<String> {
    let name = tx.text(product::MODEL, product, "full_name")?;
    let unit = tx.link_label(product::MODEL, product, "unit_id")?;
    let lot = match lot {
        Some(lot) => format!(" {}", tx.label(lot::MODEL, lot)?),
        None => String::new(),
    };
    let there = wanted.sub(missing)?.shown();
    let missing = missing.shown();
    Ok(format!(
        "'{name}'{lot}: {missing} {unit} 모자랍니다({there} {unit} 있음)."
    ))
}

//! Goods that go back: from a customer into the warehouse, or from the warehouse to a vendor.

use crate::{entry, line, lot, moves, refuse, steps, transfer};
use mbase::{Date, Dec, Res};
use mkernel::*;
use mui::AskedRow;

/// How much of a finished line can still go back.
pub fn returnable(tx: &mut Tx, move_id: i64) -> Res<Dec> {
    tx.sudo(|tx| {
        let done = tx.dec(moves::MODEL, move_id, "done")?;
        let mut left = done;
        for back in tx.links(moves::MODEL, move_id, "return_ids")? {
            let state = tx.text(moves::MODEL, back, "state")?;
            left = left.sub(match state.as_str() {
                "cancelled" => Dec::ZERO,
                "done" => tx.dec(moves::MODEL, back, "done")?,
                _ => tx.dec(moves::MODEL, back, "needed")?,
            })?;
        }
        Ok(left.max(Dec::ZERO))
    })
}

/// Not more can come back than went.
pub(crate) fn check_back(tx: &mut Tx, id: i64) -> Res<()> {
    let Some(origin) = tx.link(moves::MODEL, id, "return_of_id")? else {
        return Ok(());
    };
    let went = tx.dec(moves::MODEL, origin, "done")?;
    let mut back = Dec::ZERO;
    for own in tx.links(moves::MODEL, origin, "return_ids")? {
        if tx.text(moves::MODEL, own, "state")? == "done" {
            back = back.add(tx.dec(moves::MODEL, own, "done")?)?;
        }
    }
    if back > went {
        let (went, back) = (went.shown(), back.shown());
        let name = tx.text(moves::MODEL, id, "product_id.full_name")?;
        return Err(refuse(&format!(
            "'{name}'은(는) 모두 {went}만 반품할 수 있는데 {back}이(가) 됩니다."
        )));
    }
    check_lots(tx, id, origin)
}

/// The same for each lot and serial number, since those that go back are written by hand.
fn check_lots(tx: &mut Tx, id: i64, origin: i64) -> Res<()> {
    let went = tx.links(moves::MODEL, origin, "line_ids")?;
    for own in tx.links(moves::MODEL, id, "line_ids")? {
        let Some(lot) = tx.link(line::MODEL, own, "lot_id")? else {
            continue;
        };
        let mut left = Dec::ZERO;
        for line in &went {
            if tx.link(line::MODEL, *line, "lot_id")? == Some(lot) {
                left = left.add(tx.dec(line::MODEL, *line, "done")?)?;
            }
        }
        let back = field("lot_id")
            .eq(lot)
            .and(field("move_id.return_of_id").eq(origin));
        let back = tx.search(line::MODEL, back)?;
        if tx.sum(line::MODEL, &back, "done")? > left {
            let name = tx.label(lot::MODEL, lot)?;
            let left = left.shown();
            return Err(refuse(&format!(
                "로트·일련번호 '{name}'은(는) 모두 {left}만 반품할 수 있습니다."
            )));
        }
    }
    Ok(())
}

/// Plans the way back for some of what a finished transfer moved: its lines with quantities, in the unit in which the
/// product is counted. The lines keep whatever other modules have noted at them, such as the line of an order. The
/// result is the new transfer, which is confirmed.
pub fn create(tx: &mut Tx, transfer: i64, parts: &[(i64, Dec)]) -> Res<i64> {
    let today = tx.today();
    create_for(tx, transfer, parts, today)
}

/// `create` for another day than today, on which the goods are expected.
pub fn create_for(tx: &mut Tx, transfer: i64, parts: &[(i64, Dec)], date: Date) -> Res<i64> {
    crate::work(tx, |tx| {
        let kind = match tx.text(transfer::MODEL, transfer, "kind")?.as_str() {
            "in" => "out",
            "out" => "in",
            _ => return Err(refuse("입고와 출고만 반품할 수 있습니다.")),
        };
        if tx.text(transfer::MODEL, transfer, "state")? != "done" {
            return Err(refuse("끝난 입출고만 반품할 수 있습니다."));
        }
        let vals = vals! {
            "kind" => kind,
            "source_id" => tx.link(transfer::MODEL, transfer, "target_id")?,
            "target_id" => tx.link(transfer::MODEL, transfer, "source_id")?,
            "date" => date,
            "return_of_id" => transfer,
            "backorder_of_id" => Value::Null,
        };
        let back = transfer::copy(tx, transfer, vals)?;
        for (id, quantity) in parts {
            if quantity.is_zero() {
                continue;
            }
            check_part(tx, transfer, *id, *quantity)?;
            let vals = vals! {
                "transfer_id" => back,
                "return_of_id" => *id,
                "quantity" => *quantity,
                "unit_id" => tx.link(moves::MODEL, *id, "product_unit_id")?,
                "source_id" => tx.link(transfer::MODEL, back, "source_id")?,
                "target_id" => tx.link(transfer::MODEL, back, "target_id")?,
            };
            tx.carry_on(moves::MODEL, *id, vals)?;
        }
        if tx.links(transfer::MODEL, back, "move_ids")?.is_empty() {
            return Err(refuse("반품할 수량을 적으십시오."));
        }
        steps::confirm(tx, back)?;
        Ok(back)
    })
}

fn check_part(tx: &mut Tx, transfer: i64, id: i64, quantity: Dec) -> Res<()> {
    if !moves::of(tx, transfer, &["done"])?.contains(&id) {
        return Err(refuse("이 입출고에서 옮긴 품목이 아닙니다."));
    }
    let most = returnable(tx, id)?;
    if quantity.is_negative() || quantity > most {
        let name = tx.text(moves::MODEL, id, "product_id.full_name")?;
        let most = most.shown();
        return Err(refuse(&format!(
            "'{name}'은(는) {most}까지 반품할 수 있습니다."
        )));
    }
    Ok(())
}

/// Without quantities it asks for them.
pub(crate) fn open_action(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let [id] = ids else {
        return Err(refuse("한 건씩 반품하십시오."));
    };
    if !args.has("moves") {
        return Ok(Outcome::Dialog {
            name: "stock.return".to_string(),
            args: Vals::new(),
        });
    }
    if !tx.may_record(transfer::MODEL, *id, Access::Read)? {
        return Err(refuse("볼 수 없는 입출고입니다."));
    }
    let mut parts = Vec::new();
    for row in args.rows("moves") {
        if !row.value("quantity").is_empty() {
            parts.push((row.int("id")?, row.dec("quantity")?));
        }
    }
    let back = create(tx, *id, &parts)?;
    Ok(Outcome::open(transfer::MODEL, back))
}

/// The table of the dialog: what can still go back.
pub(crate) fn rows(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Vals> {
    let mut rows = Vec::new();
    if let [id] = ids {
        for id in moves::of(tx, *id, &["done"])? {
            let left = returnable(tx, id)?;
            if left.is_positive() {
                let name = tx.link_label(moves::MODEL, id, "product_id")?;
                let unit = tx.link_label(moves::MODEL, id, "product_unit_id")?;
                let codes = match tx.link(moves::MODEL, id, "product_id")? {
                    Some(product) => entry::codes(tx, product, None)?,
                    None => Vec::new(),
                };
                let cells = vals! {
                    "product" => format!("{name} (남은 {} {unit})", left.shown()),
                    "quantity" => left,
                };
                rows.push(AskedRow::new(id, cells).codes(&codes).cmd());
            }
        }
    }
    Ok(vals! { "moves" => rows })
}

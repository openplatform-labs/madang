//! How the people in the warehouse complete a transfer: at once if everything is there, or else by writing down what
//! they really picked or received.

mod rows;

pub(crate) use rows::{codes, rows};

use crate::complete::{self, Entry, Rest, complete_with};
use crate::{lot, moves, refuse, state, transfer};
use app_base::product;
use mbase::{Dec, Error, Res};
use mkernel::*;

/// The dialogs: for quantities only, for lots that lie there, and for the numbers of goods that arrive.
pub(crate) const PLAIN: &str = "stock.complete";
pub(crate) const LOTS: &str = "stock.complete_lots";
pub(crate) const NEW_LOTS: &str = "stock.receive_lots";

/// Completes what is ready. It asks when something isn't there or a lot has to be noted.
pub(crate) fn complete_action(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    if args.has("moves") {
        return from_answers(tx, ids, args);
    }
    let today = tx.today();
    for id in ids {
        if !needs_answers(tx, *id)? {
            complete::complete(tx, *id, today)?;
            continue;
        }
        if ids.len() == 1 {
            return enter_action(tx, ids, args);
        }
        let name = tx.label(transfer::MODEL, *id)?;
        return Err(refuse(&format!(
            "'{name}'은(는) 수량이나 번호를 적어야 합니다. 따로 여십시오."
        )));
    }
    Ok(match ids.len() {
        1 => Outcome::Notice("완료했습니다.".to_string()),
        many => Outcome::Notice(format!("{many}건을 완료했습니다.")),
    })
}

pub(crate) fn enter_action(tx: &mut Tx, ids: &[i64], _args: &Vals) -> Res<Outcome> {
    let [id] = ids else {
        return Err(refuse("한 건씩 적으십시오."));
    };
    let mut name = PLAIN;
    for id in moves::of(tx, *id, &state::OPEN)? {
        if is_tracked(tx, id)? {
            let is_from_stock = moves::is_counted(tx, id, "source_id")?;
            name = if is_from_stock { LOTS } else { NEW_LOTS };
        }
    }
    Ok(Outcome::Dialog {
        name: name.to_string(),
        args: Vals::new(),
    })
}

/// Whether completing takes more than a click.
fn needs_answers(tx: &mut Tx, transfer: i64) -> Res<bool> {
    if tx.text(transfer::MODEL, transfer, "state")? != "ready" {
        return Ok(true);
    }
    for id in moves::of(tx, transfer, &state::OPEN)? {
        let is_arriving = !moves::is_counted(tx, id, "source_id")?;
        if is_arriving && is_tracked(tx, id)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn is_tracked(tx: &mut Tx, id: i64) -> Res<bool> {
    Ok(tx.text(moves::MODEL, id, "product_id.tracking")? != "none")
}

fn from_answers(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let [id] = ids else {
        return Err(refuse("한 건씩 적으십시오."));
    };
    let entries = entries(tx, args)?;
    let rest = if args.text("rest") == "drop" {
        Rest::Drop
    } else {
        Rest::Later
    };
    let date = match args.value("date") {
        Value::Date(date) => date,
        _ => tx.today(),
    };
    Ok(Outcome::Notice(
        match complete_with(tx, *id, &entries, rest, date)? {
            Some(later) => {
                let name = tx.label(transfer::MODEL, later)?;
                format!("완료했습니다. 나머지는 {name}(으)로 남겼습니다.")
            }
            None => "완료했습니다.".to_string(),
        },
    ))
}

/// One entry for each line, from all rows with its goods.
fn entries(tx: &mut Tx, args: &Vals) -> Res<Vec<Entry>> {
    let mut entries: Vec<Entry> = Vec::new();
    let mut nameless = None;
    for row in args.rows("moves") {
        let move_id = row.int("id")?;
        let quantity = match row.value("quantity") {
            Value::Null => Dec::ZERO,
            _ => row.dec("quantity")?,
        };
        if quantity.is_zero() {
            continue;
        }
        let kind = match tx.link(moves::MODEL, move_id, "product_id")? {
            Some(product) => lot::tracking(tx, product)?,
            None => lot::Tracking::None,
        };
        let is_serial = kind == lot::Tracking::Serial;
        let lots = read(&row.text("lots"), quantity, is_serial)?;
        let is_arriving = !moves::is_counted(tx, move_id, "source_id")?;
        if lots.is_empty() && is_serial && is_arriving && quantity == Dec::ONE {
            nameless = Some(move_id); // a piece that didn't come
            continue;
        }
        // Numbers that were pasted into the row of one piece stand for as many.
        let quantity = if is_serial && quantity == Dec::ONE && lots.len() > 1 {
            let parts: Vec<Dec> = lots.iter().map(|(_, part)| *part).collect();
            Dec::sum(&parts)?
        } else {
            quantity
        };
        match entries.iter_mut().find(|entry| entry.move_id == move_id) {
            Some(entry) => {
                if entry.lots.is_empty() != lots.is_empty() {
                    return Err(no_number(tx, move_id)?);
                }
                entry.quantity = entry.quantity.add(quantity)?;
                entry.lots.extend(lots);
            }
            None => entries.push(Entry {
                move_id,
                quantity,
                lots,
            }),
        }
    }
    match nameless {
        Some(id) if entries.is_empty() => Err(no_number(tx, id)?),
        _ => Ok(entries),
    }
}

fn no_number(tx: &mut Tx, id: i64) -> Res<Error> {
    let name = match tx.link(moves::MODEL, id, "product_id")? {
        Some(product) => tx.text(product::MODEL, product, "full_name")?,
        None => String::new(),
    };
    Ok(refuse(&format!("'{name}'의 로트·일련번호를 적으십시오.")))
}

/// Reads `L1=30, L2=20` or `S001, S002`. A single lot without a quantity takes all of it.
fn read(text: &str, quantity: Dec, is_serial: bool) -> Res<Vec<(String, Dec)>> {
    let names: Vec<&str> = text
        .split(',')
        .map(|part: &str| part.trim())
        .filter(|part| !part.is_empty())
        .collect();
    let mut lots = Vec::new();
    for name in &names {
        let (name, part) = match name.split_once('=') {
            Some((name, part)) => {
                let part = Dec::parse(part.trim()).map_err(|_| {
                    refuse(&format!("'{name}'의 수량을 숫자로 적으십시오. 예: L1=30"))
                })?;
                (name.trim(), part)
            }
            None if names.len() == 1 && !is_serial => (*name, quantity),
            None => (*name, Dec::ONE),
        };
        lots.push((name.to_string(), part));
    }
    Ok(lots)
}

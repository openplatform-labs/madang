//! What the people in the warehouse do in a random season.

use crate::firm::*;
use crate::hands::*;
use mbase::{Dec, Res};
use mkernel::*;

const COUNT: &str = "stock.count";

pub const WORK: &[(&str, Work)] = &[
    ("complete", complete),
    ("complete", complete),
    ("complete", complete),
    ("complete", complete),
    ("complete", complete),
    ("complete", complete),
    ("send back", send_back),
    ("send back", send_back),
    ("cancel transfer", cancel),
    ("claim", claim),
    ("change transfer", change),
    ("shift", shift),
    ("scrap", scrap),
    ("count", count),
    ("post count", post_count),
    ("post count", post_count),
    ("revalue", revalue),
];

fn open() -> Domain {
    field("state").is_in(["draft", "waiting", "partial", "ready"])
}

/// All of it, less, or more than expected, today or some time ago.
fn complete(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let Some(id) = hands.any(tx, TRANSFER, open())? else {
        return Ok(false);
    };
    if tx.text(TRANSFER, id, "state")? == "ready" && hands.chance.once_in(3) {
        tx.run_action(TRANSFER, "complete", &[id], &vals! {})?;
        return Ok(true);
    }
    let is_whole = hands.chance.once_in(2);
    let mut rows = Vec::new();
    for own in tx.links(TRANSFER, id, "move_ids")? {
        let product = tx.link(GOODS, own, "product_id")?.unwrap();
        let needed = tx.dec(GOODS, own, "needed")?;
        let quantity = match hands.chance.below(5) {
            _ if is_whole => needed,
            0 => Dec::ZERO,
            1 | 2 => hands.quantity(tx, product)?,
            _ => hands.quantity(tx, product)?.min(needed),
        };
        let mut row = vals! { "id" => own, "quantity" => quantity };
        let is_arriving = tx.text(TRANSFER, id, "kind")? == "in";
        if is_arriving && tx.link(GOODS, own, "return_of_id")?.is_none() {
            let tracking = tx.text(GOODS, own, "product_id.tracking")?;
            row.put("lots", hands.lots(&tracking, quantity)?);
        } else if is_arriving {
            let sent = tx.link(GOODS, own, "return_of_id")?.unwrap();
            row.put("lots", sent_lots(tx, sent, quantity)?);
        }
        rows.push(Cmd::Create(row));
    }
    let args = vals! {
        "moves" => rows,
        "date" => hands.day(tx, 40)?,
        "rest" => if hands.chance.once_in(4) { "drop" } else { "later" },
    };
    tx.run_action(TRANSFER, "complete", &[id], &args)?;
    Ok(true)
}

/// The numbers of what went out, written like in the dialog.
fn sent_lots(tx: &mut Tx, sent: i64, quantity: Dec) -> Res<String> {
    let mut names = Vec::new();
    let mut left = quantity;
    for line in tx.links(GOODS, sent, "line_ids")? {
        let Some(lot) = tx.link("stock.move.line", line, "lot_id")? else {
            continue;
        };
        let part = tx.dec("stock.move.line", line, "done")?.min(left);
        if part.is_positive() {
            names.push(format!("{}={part}", tx.label("stock.lot", lot)?));
            left = left.sub(part)?;
        }
    }
    Ok(names.join(", "))
}

fn send_back(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let done = field("state")
        .eq("done")
        .and(field("kind").is_in(["in", "out"]));
    let Some(id) = hands.any(tx, TRANSFER, done)? else {
        return Ok(false);
    };
    let mut rows = Vec::new();
    for own in tx.links(TRANSFER, id, "move_ids")? {
        if tx.text(GOODS, own, "state")? != "done" {
            continue;
        }
        let product = tx.link(GOODS, own, "product_id")?.unwrap();
        let done = tx.dec(GOODS, own, "done")?;
        let part = if hands.chance.once_in(2) {
            done
        } else {
            hands.quantity(tx, product)?.min(done)
        };
        rows.push(Cmd::Create(vals! { "id" => own, "quantity" => part }));
    }
    tx.run_action(TRANSFER, "return", &[id], &vals! { "moves" => rows })?;
    Ok(true)
}

fn cancel(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    on_one(hands, tx, TRANSFER, open(), "cancel", &vals! {})
}

fn claim(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let short = field("state")
        .is_in(["waiting", "partial"])
        .and(field("kind").eq("out"));
    on_one(hands, tx, TRANSFER, short, "claim", &vals! {})
}

/// Another day, or some more goods that nobody ordered.
fn change(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let Some(id) = hands.any(tx, TRANSFER, open())? else {
        return Ok(false);
    };
    if hands.chance.once_in(2) {
        let date = tx.today().add_days(3)?;
        tx.set(TRANSFER, id, "date", date)?;
        return Ok(true);
    }
    let product = hands.chance.pick(&hands.products).unwrap();
    let vals = vals! {
        "transfer_id" => id,
        "product_id" => product,
        "quantity" => hands.quantity(tx, product)?,
    };
    tx.create(GOODS, vals)?;
    Ok(true)
}

fn shift(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let Some(id) = hands.any(tx, QUANT, field("quantity").gt(Dec::ZERO))? else {
        return Ok(false);
    };
    let places = tx.search("stock.location", field("kind").eq("internal"))?;
    let args = vals! {
        "target_id" => hands.chance.pick(&places),
        "quantity" => hands.number(9).add(Dec::ONE)?.min(tx.dec(QUANT, id, "quantity")?),
        "note" => "자리 정리",
    };
    tx.run_action(QUANT, "move", &[id], &args)?;
    Ok(true)
}

fn scrap(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let args = vals! { "quantity" => 1, "note" => "젖음" };
    let there = field("quantity").gt(Dec::ZERO);
    on_one(hands, tx, QUANT, there, "scrap", &args)
}

fn count(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let Some(id) = hands.any(tx, QUANT, Domain::All)? else {
        return Ok(false);
    };
    let product = tx.link(QUANT, id, "product_id")?.unwrap();
    let tracking = tx.text(QUANT, id, "product_id.tracking")?;
    let found = match tracking.as_str() {
        "serial" => hands.number(2),
        _ => hands.quantity(tx, product)?,
    };
    let rows = vec![Cmd::Create(vals! { "id" => id, "counted" => found })];
    tx.run_action(QUANT, "count", &[id], &vals! { "counts" => rows })?;
    Ok(true)
}

/// Only the manager may.
fn post_count(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let counted = field("state").eq("counted");
    if !tx.has_group(app_stock::MANAGER)? {
        return Ok(false);
    }
    on_one(hands, tx, COUNT, counted, "post", &vals! {})
}

fn revalue(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    if !tx.has_group(app_stock::MANAGER)? {
        return Ok(false);
    }
    let product = hands.chance.pick(&hands.products).unwrap();
    let args = vals! { "cost" => hands.price()?, "note" => "시세" };
    tx.run_action("product.product", "revalue", &[product], &args)?;
    Ok(true)
}

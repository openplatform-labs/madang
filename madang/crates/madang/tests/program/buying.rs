//! What buyers do in a random season.

use crate::firm::*;
use crate::hands::*;
use mbase::Res;
use mkernel::*;

pub const WORK: &[(&str, Work)] = &[
    ("request", request),
    ("request", request),
    ("order", order),
    ("order", order),
    ("order", order),
    ("give", give),
    ("approve", approve),
    ("change bought line", change),
    ("change bought line", change),
    ("add bought line", add_line),
    ("bill", bill),
    ("bill", bill),
    ("bill", bill),
    ("stop", stop),
    ("cancel purchase", cancel),
    ("reopen purchase", reopen),
    ("due", due),
];

fn line(hands: &mut Hands, tx: &mut Tx) -> Res<Vals> {
    let product = hands.chance.pick(&hands.products).unwrap();
    let mut vals = vals! {
        "product_id" => product,
        "quantity" => hands.quantity(tx, product)?,
    };
    if !hands.chance.once_in(3) {
        vals.put("unit_price", hands.price()?);
    }
    if hands.chance.once_in(4) {
        vals.put("discount", hands.number(100));
    }
    if hands.chance.once_in(5) {
        let key = ["standard", "zero", "included"][hands.chance.below(3)];
        let tax = tx.xid(&format!("account.tax/purchase_{key}"))?;
        vals.put("tax_ids", vec![tax]);
    }
    Ok(vals)
}

fn write(hands: &mut Hands, tx: &mut Tx) -> Res<i64> {
    let mut lines = Vec::new();
    for _ in 0..=hands.chance.below(3) {
        lines.push(Cmd::Create(line(hands, tx)?));
    }
    let vals = vals! {
        "partner_id" => hands.chance.pick(&hands.vendors),
        "date" => hands.day(tx, 30)?,
        "line_ids" => lines,
    };
    tx.create(PURCHASE, vals)
}

fn request(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    write(hands, tx)?;
    Ok(true)
}

fn order(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let id = write(hands, tx)?;
    tx.run_action(PURCHASE, "confirm", &[id], &vals! {})?;
    Ok(true)
}

fn give(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let open = field("state").is_in(["draft", "sent"]);
    on_one(hands, tx, PURCHASE, open, "confirm", &vals! {})
}

fn approve(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    if !tx.has_group(app_purchase::MANAGER)? {
        return Ok(false);
    }
    let waiting = field("state").eq("to_approve");
    if hands.chance.once_in(4) {
        let args = vals! { "reason" => "너무 비쌈" };
        return on_one(hands, tx, PURCHASE, waiting, "reject", &args);
    }
    on_one(hands, tx, PURCHASE, waiting, "approve", &vals! {})
}

fn change(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let own = field("kind").eq("item").and(field("state").eq("confirmed"));
    let Some(id) = hands.any(tx, BOUGHT, own)? else {
        return Ok(false);
    };
    match hands.chance.below(4) {
        0 => {
            let price = hands.price()?;
            tx.set(BOUGHT, id, "unit_price", price)?;
        }
        1 => {
            let discount = hands.number(100);
            tx.set(BOUGHT, id, "discount", discount)?;
        }
        _ => {
            let product = tx.link(BOUGHT, id, "product_id")?.unwrap();
            let quantity = hands.quantity(tx, product)?;
            tx.set(BOUGHT, id, "quantity", quantity)?;
        }
    }
    Ok(true)
}

fn add_line(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let open = field("state").is_in(["draft", "confirmed"]);
    let Some(id) = hands.any(tx, PURCHASE, open)? else {
        return Ok(false);
    };
    let vals = line(hands, tx)?.set("order_id", id);
    tx.create(BOUGHT, vals)?;
    Ok(true)
}

fn bill(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let is_ahead = hands.chance.once_in(4);
    let mut open = field("state").eq("confirmed");
    if !is_ahead {
        open = open.and(field("invoice_state").is_in(["to_bill", "refund"]));
    }
    let mut ids = Vec::new();
    for _ in 0..=hands.chance.below(2) {
        ids.extend(hands.any(tx, PURCHASE, open.clone())?);
    }
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        return Ok(false);
    }
    let args = vals! {
        "date" => hands.day(tx, 40)?,
        "ahead" => is_ahead,
        "ref" => "T-1",
    };
    tx.run_action(PURCHASE, "bill", &ids, &args)?;
    Ok(true)
}

fn stop(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let partial = field("receipt_state").eq("partial");
    on_one(hands, tx, PURCHASE, partial, "stop", &vals! {})
}

fn cancel(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let open = field("state").ne("cancelled");
    on_one(hands, tx, PURCHASE, open, "cancel", &vals! {})
}

fn reopen(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let gone = field("state").eq("cancelled");
    on_one(hands, tx, PURCHASE, gone, "reopen", &vals! {})
}

fn due(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let open = field("state").eq("confirmed");
    let Some(id) = hands.any(tx, PURCHASE, open)? else {
        return Ok(false);
    };
    let due = tx.today().add_days(9)?;
    tx.set(PURCHASE, id, "due", due)?;
    Ok(true)
}

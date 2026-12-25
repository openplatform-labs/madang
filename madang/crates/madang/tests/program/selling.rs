//! What sellers do in a random season.

use crate::firm::*;
use crate::hands::*;
use mbase::Res;
use mkernel::*;

pub const WORK: &[(&str, Work)] = &[
    ("quote", quote),
    ("quote", quote),
    ("quote and confirm", quote_and_confirm),
    ("quote and confirm", quote_and_confirm),
    ("confirm", confirm),
    ("change sold quantity", change_quantity),
    ("change sold quantity", change_quantity),
    ("change sold price", change_price),
    ("add sold line", add_line),
    ("invoice", invoice),
    ("invoice", invoice),
    ("invoice", invoice),
    ("invoice some", invoice_some),
    ("invoice some", invoice_some),
    ("deposit", deposit),
    ("deposit", deposit),
    ("serve", serve),
    ("serve", serve),
    ("cancel sale", cancel),
    ("reset sale", reset),
    ("replan", replan),
    ("finish sale", finish),
    ("reopen sale", reopen),
    ("lock sale", lock),
];

fn line(hands: &mut Hands, tx: &mut Tx) -> Res<Vals> {
    let product = hands.chance.pick(&hands.products).unwrap();
    let mut vals = vals! {
        "product_id" => product,
        "quantity" => hands.quantity(tx, product)?,
    };
    if hands.chance.once_in(3) {
        vals.put("unit_price", hands.price()?);
    }
    if hands.chance.once_in(4) {
        vals.put("discount", hands.number(100));
    }
    if hands.chance.once_in(5) {
        let key = ["standard", "zero", "included"][hands.chance.below(3)];
        vals.put("tax_ids", vec![tx.xid(&format!("account.tax/sale_{key}"))?]);
    }
    Ok(vals)
}

fn write(hands: &mut Hands, tx: &mut Tx) -> Res<i64> {
    let mut lines = Vec::new();
    for _ in 0..=hands.chance.below(3) {
        lines.push(Cmd::Create(line(hands, tx)?));
    }
    let vals = vals! {
        "partner_id" => hands.chance.pick(&hands.customers),
        "date" => hands.day(tx, 30)?,
        "line_ids" => lines,
    };
    tx.create(ORDER, vals)
}

fn quote(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    write(hands, tx)?;
    Ok(true)
}

fn quote_and_confirm(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let id = write(hands, tx)?;
    tx.run_action(ORDER, "confirm", &[id], &vals! { "asked" => true })?;
    Ok(true)
}

fn confirm(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let open = field("state").is_in(["draft", "sent"]);
    let args = vals! { "asked" => true, "win" => hands.chance.once_in(2) };
    on_one(hands, tx, ORDER, open, "confirm", &args)
}

fn item(hands: &mut Hands, tx: &mut Tx) -> Res<Option<i64>> {
    let own = field("kind")
        .eq("item")
        .and(field("state").is_in(["draft", "confirmed"]));
    hands.any(tx, SOLD, own)
}

fn change_quantity(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let Some(id) = item(hands, tx)? else {
        return Ok(false);
    };
    let product = tx.link(SOLD, id, "product_id")?.unwrap();
    let quantity = match hands.chance.below(4) {
        0 => tx.dec(SOLD, id, "delivered")?,
        _ => hands.quantity(tx, product)?,
    };
    tx.set(SOLD, id, "quantity", quantity)?;
    Ok(true)
}

fn change_price(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let Some(id) = item(hands, tx)? else {
        return Ok(false);
    };
    if hands.chance.once_in(3) {
        let discount = hands.number(100);
        tx.set(SOLD, id, "discount", discount)?;
    } else {
        let price = hands.price()?;
        tx.set(SOLD, id, "unit_price", price)?;
    }
    Ok(true)
}

fn add_line(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let open = field("state").is_in(["draft", "confirmed"]);
    let Some(id) = hands.any(tx, ORDER, open)? else {
        return Ok(false);
    };
    let vals = line(hands, tx)?.set("order_id", id);
    tx.create(SOLD, vals)?;
    Ok(true)
}

fn due() -> Domain {
    field("invoice_state")
        .is_in(["due", "refund"])
        .and(field("is_closed").eq(false))
}

fn invoice(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let mut ids = Vec::new();
    for _ in 0..=hands.chance.below(3) {
        ids.extend(hands.any(tx, ORDER, due())?);
    }
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        return Ok(false);
    }
    tx.run_action(ORDER, "invoice", &ids, &vals! {})?;
    for id in ids {
        if hands.is_rough {
            break;
        }
        let gap = tx.sudo(|tx| app_sale::check::gap(tx, id))?;
        if !gap.is_zero() {
            return wrong(format!("order {id} is {gap} off right after its invoice"));
        }
    }
    Ok(true)
}

fn invoice_some(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let open = field("invoice_state")
        .eq("due")
        .and(field("is_closed").eq(false));
    let Some(id) = hands.any(tx, ORDER, open)? else {
        return Ok(false);
    };
    let mut lines = Vec::new();
    for own in tx.links(ORDER, id, "line_ids")? {
        let open = tx.dec(SOLD, own, "to_invoice")?;
        if open.is_zero() || hands.chance.once_in(3) {
            continue;
        }
        let part = hands.number(5).min(open);
        lines.push(Cmd::Create(vals! { "id" => own, "quantity" => part }));
    }
    let args = vals! { "lines" => lines, "takes_deposits" => hands.chance.once_in(2) };
    tx.run_action(ORDER, "invoice_some", &[id], &args)?;
    Ok(true)
}

fn deposit(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let args = if hands.chance.once_in(2) {
        vals! { "percent" => hands.number(60) }
    } else {
        vals! { "amount" => hands.number(100_000) }
    };
    let open = field("state").eq("confirmed");
    on_one(hands, tx, ORDER, open, "deposit", &args)
}

fn serve(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let own = field("kind")
        .eq("item")
        .and(field("is_goods").eq(false))
        .and(field("state").eq("confirmed"));
    let Some(id) = hands.any(tx, SOLD, own)? else {
        return Ok(false);
    };
    let order = tx.link(SOLD, id, "order_id")?.unwrap();
    let row = vals! { "id" => id, "quantity" => hands.number(9) };
    let args = vals! { "lines" => vec![Cmd::Create(row)] };
    tx.run_action(ORDER, "serve", &[order], &args)?;
    Ok(true)
}

fn cancel(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let open = field("state").ne("cancelled");
    on_one(hands, tx, ORDER, open, "cancel", &vals! {})
}

fn reset(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let gone = field("state").eq("cancelled");
    on_one(hands, tx, ORDER, gone, "reset", &vals! {})
}

fn replan(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let short = field("has_missing").eq(true);
    on_one(hands, tx, ORDER, short, "replan", &vals! {})
}

fn finish(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let open = field("state")
        .eq("confirmed")
        .and(field("is_closed").eq(false));
    on_one(hands, tx, ORDER, open, "finish", &vals! {})
}

fn reopen(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let closed = field("is_closed").eq(true);
    on_one(hands, tx, ORDER, closed, "reopen", &vals! {})
}

fn lock(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let open = field("state").eq("confirmed");
    let Some(id) = hands.any(tx, ORDER, open)? else {
        return Ok(false);
    };
    let is_locked = tx.flag(ORDER, id, "is_locked")?;
    if is_locked && !tx.has_group(app_crm::MANAGER)? {
        return Ok(false);
    }
    let action = if is_locked { "unlock" } else { "lock" };
    tx.run_action(ORDER, action, &[id], &vals! {})?;
    Ok(true)
}

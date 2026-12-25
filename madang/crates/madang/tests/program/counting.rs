//! What the accountant does in a random season, and what the administrator sets.

use crate::firm::*;
use crate::hands::*;
use mbase::{Date, Dec, Res};
use mkernel::*;

pub const WORK: &[(&str, Work)] = &[
    ("post", post),
    ("post", post),
    ("post", post),
    ("post", post),
    ("post many", post_many),
    ("change draft", change_draft),
    ("cancel draft", cancel_draft),
    ("reset", reset),
    ("reset", reset),
    ("refund", refund),
    ("refund", refund),
    ("pay", pay),
    ("pay", pay),
    ("pay", pay),
    ("pay", pay),
    ("pay a part", pay_a_part),
    ("pay a part", pay_a_part),
    ("advance", advance),
    ("settle", settle),
    ("reset payment", reset_payment),
    ("cancel payment", cancel_payment),
    ("match", pair),
    ("match", pair),
    ("unmatch", unmatch),
    ("undo", undo),
    ("take orders", take_orders),
    ("write entry", write_entry),
];

pub const SETTINGS: &[(&str, Work)] = &[
    ("rate", rate),
    ("rate", rate),
    ("close", close),
    ("close", close),
    ("accounts", accounts),
];

fn documents() -> Domain {
    field("kind").ne("entry")
}

fn post(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let draft = field("state").eq("draft");
    on_one(hands, tx, ENTRY, draft, "post", &vals! {})
}

fn post_many(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let mut ids = Vec::new();
    for _ in 0..3 {
        ids.extend(hands.any(tx, ENTRY, field("state").eq("draft"))?);
    }
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        return Ok(false);
    }
    tx.run_action(ENTRY, "post", &ids, &vals! {})?;
    Ok(true)
}

/// The vendor wrote something else, or the day is another one.
fn change_draft(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let mut draft = field("state").eq("draft").and(documents());
    if !hands.is_rough {
        draft = draft.and(field("side").eq("purchase"));
    }
    let Some(id) = hands.any(tx, ENTRY, draft)? else {
        return Ok(false);
    };
    if hands.chance.once_in(3) {
        let day = hands.day(tx, 40)?;
        tx.set(ENTRY, id, "invoice_date", day)?;
        return Ok(true);
    }
    let own = field("item_of").eq(id).and(field("kind").eq("item"));
    let Some(item) = hands.any(tx, LINE, own)? else {
        return Ok(false);
    };
    match hands.chance.below(4) {
        0 => {
            let quantity = hands.number(12);
            tx.set(LINE, item, "quantity", quantity)?;
        }
        1 => tx.delete(LINE, &[item])?,
        _ => {
            let price = hands.price()?;
            tx.set(LINE, item, "unit_price", price)?;
        }
    }
    Ok(true)
}

fn cancel_draft(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let draft = field("state")
        .eq("draft")
        .and(field("payment_ids").is_empty());
    on_one(hands, tx, ENTRY, draft, "cancel", &vals! {})
}

fn is_own() -> Domain {
    field("is_exchange")
        .eq(false)
        .and(field("is_automatic").eq(false))
}

fn reset(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let done = field("state")
        .ne("draft")
        .and(is_own())
        .and(field("payment_ids").is_empty());
    on_one(hands, tx, ENTRY, done, "reset", &vals! {})
}

fn refund(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let posted = field("state").eq("posted").and(is_own());
    let args = vals! {
        "date" => hands.day(tx, 30)?,
        "mode" => if hands.chance.once_in(3) { "draft" } else { "now" },
        "reason" => "금액 정정",
    };
    on_one(hands, tx, ENTRY, posted, "reverse", &args)
}

fn is_open() -> Domain {
    documents()
        .and(field("state").eq("posted"))
        .and(field("payment_state").is_in(["not_paid", "partial"]))
}

fn pay(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let mut ids = Vec::new();
    for _ in 0..=hands.chance.below(3) {
        ids.extend(hands.any(tx, ENTRY, is_open())?);
    }
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        return Ok(false);
    }
    let args = vals! { "date" => hands.day(tx, 30)? };
    tx.run_action(ENTRY, "pay", &ids, &args)?;
    Ok(true)
}

fn pay_a_part(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let Some(id) = hands.any(tx, ENTRY, is_open())? else {
        return Ok(false);
    };
    let open = tx.dec(ENTRY, id, "residual")?;
    let part = open.mul_div(hands.number(12), Dec::from(10))?;
    let banks = tx.search("account.journal", field("type").is_in(["bank", "cash"]))?;
    let mut args = vals! {
        "date" => hands.day(tx, 30)?,
        "amount" => part.round_digits(0)?,
        "rest" => if hands.chance.once_in(3) { "close" } else { "open" },
        "journal" => hands.chance.pick(&banks),
    };
    if tx.flag(ENTRY, id, "is_foreign")? && hands.chance.once_in(2) {
        args.put("book_amount", hands.number(900_000));
    }
    tx.run_action(ENTRY, "pay", &[id], &args)?;
    Ok(true)
}

/// Money for which there is no invoice yet.
fn advance(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let is_customer = hands.chance.once_in(2);
    let partner = if is_customer {
        hands.chance.pick(&hands.customers)
    } else {
        hands.chance.pick(&hands.vendors)
    };
    let vals = vals! {
        "direction" => if hands.chance.once_in(4) == is_customer { "out" } else { "in" },
        "role" => if is_customer { "customer" } else { "vendor" },
        "partner_id" => partner,
        "currency_id" => hands.chance.pick(&hands.currencies),
        "amount" => hands.number(90_000).add(Dec::ONE)?,
        "date" => hands.day(tx, 30)?,
    };
    let id = tx.create(PAYMENT, vals)?;
    if !hands.chance.once_in(4) {
        tx.run_action(PAYMENT, "post", &[id], &vals! {})?;
    }
    Ok(true)
}

fn settle(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let open = field("state").eq("posted").and(field("unmatched").ne(0));
    on_one(hands, tx, PAYMENT, open, "settle", &vals! {})
}

fn reset_payment(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let done = field("state").ne("draft");
    on_one(hands, tx, PAYMENT, done, "reset", &vals! {})
}

fn cancel_payment(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let draft = field("state").eq("draft");
    on_one(hands, tx, PAYMENT, draft, "cancel", &vals! {})
}

/// With what the dialog offers, or with less of it.
fn pair(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let Some(id) = hands.any(tx, ENTRY, is_open())? else {
        return Ok(false);
    };
    let is_sale = tx.text(ENTRY, id, "side")? == "sale";
    let is_refund = tx.text(ENTRY, id, "kind")?.ends_with("refund");
    let wanted = field("is_open")
        .eq(true)
        .and(field("state").eq("posted"))
        .and(field("partner_id").eq(tx.link(ENTRY, id, "commercial_id")?))
        .and(field("currency_id").eq(tx.link(ENTRY, id, "currency_id")?))
        .and(if is_sale == is_refund {
            field("residual_currency").gt(0)
        } else {
            field("residual_currency").lt(0)
        });
    let Some(line) = hands.any(tx, LINE, wanted)? else {
        return Ok(false);
    };
    let open = tx.dec(LINE, line, "residual_currency")?.abs()?;
    let most = open.min(tx.dec(ENTRY, id, "residual")?);
    let part = most.mul_div(hands.number(10).add(Dec::ONE)?, Dec::from(10))?;
    let row = vals! { "id" => line, "amount" => part.round_digits(2)?.min(most) };
    let args = vals! { "rows" => vec![Cmd::Create(row)] };
    tx.run_action(ENTRY, "match", &[id], &args)?;
    Ok(true)
}

fn unmatch(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let own = field("state")
        .eq("posted")
        .and(field("is_exchange").eq(false))
        .and(
            field("debit_match_ids")
                .is_set()
                .or(field("credit_match_ids").is_set()),
        );
    let Some(id) = hands.any(tx, ENTRY, own)? else {
        return Ok(false);
    };
    let mut rows = Vec::new();
    for side in ["debit_match_ids", "credit_match_ids"] {
        for own in tx.links(ENTRY, id, side)? {
            rows.push(Cmd::Create(vals! { "id" => own, "undo" => true }));
        }
    }
    tx.run_action(ENTRY, "unmatch", &[id], &vals! { "rows" => rows })?;
    Ok(true)
}

fn undo(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let own = field("is_exchange").eq(false);
    on_one(hands, tx, MATCH, own, "undo", &vals! {})
}

/// A bill that begins empty and takes what was ordered.
fn take_orders(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let due = field("invoice_state").is_in(["to_bill", "refund"]);
    let Some(order) = hands.any(tx, PURCHASE, due)? else {
        return Ok(false);
    };
    let vals = vals! {
        "kind" => "purchase_bill",
        "partner_id" => tx.link(PURCHASE, order, "partner_id")?,
        "currency_id" => tx.link(PURCHASE, order, "currency_id")?,
        "invoice_date" => hands.day(tx, 30)?,
    };
    let bill = tx.create(ENTRY, vals)?;
    let mut rows = Vec::new();
    for line in tx.links(PURCHASE, order, "line_ids")? {
        let owed = tx.dec(BOUGHT, line, "to_bill")?.round_digits(4)?;
        if !owed.is_zero() {
            rows.push(Cmd::Create(vals! { "id" => line, "quantity" => owed }));
        }
    }
    tx.run_action(ENTRY, "take_orders", &[bill], &vals! { "lines" => rows })?;
    Ok(true)
}

/// By hand, also on the accounts of customers and in another currency.
fn write_entry(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let amount = hands.number(900_000).add(Dec::ONE)?;
    let mut lines = Vec::new();
    for (side, codes) in [
        ("debit", ["1020", "1110", "6150"]),
        ("credit", ["1020", "2010", "7020"]),
    ] {
        let account = tx.xid(&format!("account.account/{}", codes[hands.chance.below(3)]))?;
        let mut line = vals! {
            "account_id" => account,
            "partner_id" => hands.chance.pick(&hands.customers),
            side => amount,
        };
        if hands.chance.once_in(3) {
            let foreign = hands.number(900).add(Dec::ONE)?;
            let signed = if side == "debit" {
                foreign
            } else {
                foreign.neg()?
            };
            line.put("currency_id", hands.currencies[1]);
            line.put("amount_currency", signed);
        }
        lines.push(Cmd::Create(line));
    }
    let vals = vals! { "date" => hands.day(tx, 30)?, "line_ids" => lines };
    let id = tx.create(ENTRY, vals)?;
    tx.run_action(ENTRY, "post", &[id], &vals! {})?;
    Ok(true)
}

fn rate(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    if !hands.is_rough {
        return Ok(false);
    }
    let day = hands.day(tx, 60)?;
    note_rate(hands, tx, day)?;
    Ok(true)
}

pub fn note_rate(hands: &mut Hands, tx: &mut Tx, day: Date) -> Res<()> {
    let place = hands.chance.below(3).saturating_add(1);
    let start = [Dec::ONE, Dec::from(1300), Dec::from(900), Dec::from(185)][place];
    let vals = vals! {
        "currency_id" => hands.currencies[place],
        "date" => day,
        "value" => start.add(hands.number(9000).mul(dec("0.01"))?)?,
    };
    tx.create("res.currency.rate", vals)?;
    Ok(())
}

/// Until some day of the last weeks, or not at all any more.
fn close(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let company = tx.xid("base.company")?;
    let own = app_account::settings::of(tx, company)?;
    let until = if hands.chance.once_in(3) {
        Value::Null
    } else {
        let days = i32::try_from(hands.chance.below(40)).unwrap_or(0);
        Value::from(tx.today().add_days(days.saturating_neg())?)
    };
    let name = if hands.chance.once_in(12) {
        "hard_lock_date"
    } else {
        "lock_date"
    };
    tx.set("account.settings", own, name, until)?;
    Ok(true)
}

/// A product goes to another category, whose stock is on another account.
fn accounts(hands: &mut Hands, tx: &mut Tx) -> Res<bool> {
    let found = tx.search("product.category", Domain::All)?;
    let category = hands.chance.pick(&found).unwrap();
    if hands.chance.once_in(2) {
        let product = hands.chance.pick(&hands.products[..7]);
        tx.set("product.product", product.unwrap(), "category_id", category)?;
        return Ok(true);
    }
    let known = tx.find("account.account", field("code").eq("1219"))?;
    let other = match known {
        Some(known) => known,
        None => {
            let vals = vals! { "code" => "1219", "name" => "다른 상품", "type" => "inventory" };
            tx.create("account.account", vals)?
        }
    };
    let usual = tx.xid("account.account/1210")?;
    let account = hands.chance.pick(&[other, usual]);
    tx.set("product.category", category, "stock_id", account)?;
    Ok(true)
}

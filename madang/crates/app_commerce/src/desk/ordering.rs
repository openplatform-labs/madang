//! From the cart to the order. One cart makes one order at most, however often it is sent.

use super::goods::{visible, wanted};
use super::{amount, bad, denied, maybe, missing, own, papers, places, proof, words};
use crate::member::Me;
use crate::order::{self as ours, Wish};
use crate::{cart as carts, channel, mark};
use app_base::{partner, product};
use app_sale::{line, order};
use mbase::platform::log;
use mbase::{Dec, Error, Json, Res};
use mkernel::*;

/// How long the number that they give an order may be.
const LONGEST: usize = 100;

fn buyer(me: &Me) -> Res<()> {
    if me.buys { Ok(()) } else { Err(denied()) }
}

fn of_body(tx: &mut Tx, me: &Me, body: &Json) -> Res<i64> {
    buyer(me)?;
    let mark = body.str("cart").map_err(|_| bad("cart"))?;
    own(tx, carts::MODEL, &carts::of(me), mark)
}

/// A new cart, or other goods in one that is there.
pub(super) fn cart(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    buyer(me)?;
    let goods = wanted(tx, me, body)?;
    let id = match maybe(body, "cart")? {
        Some(mark) => {
            let id = own(tx, carts::MODEL, &carts::of(me), mark)?;
            tx.sudo(|tx| {
                if tx.link(carts::MODEL, id, "order_id")?.is_some() {
                    return Err(Error::Conflict("이미 주문한 장바구니입니다.".to_string()));
                }
                carts::fill(tx, id, &goods)
            })?;
            id
        }
        None => tx.sudo(|tx| carts::make(tx, me, &goods))?,
    };
    told(tx, id)
}

pub(super) fn one_cart(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    let id = of_body(tx, me, body)?;
    let mut told = told(tx, id)?;
    // Whoever lost the answer to their order finds it again with this.
    if let Some(made) = tx.sudo(|tx| tx.link(carts::MODEL, id, "order_id"))?
        && let Json::Obj(fields) = &mut told
    {
        fields.push(("order".to_string(), papers::order(tx, me, made)?));
    }
    Ok(told)
}

fn told(tx: &mut Tx, cart: i64) -> Res<Json> {
    let mark = mark::of(tx, carts::MODEL, cart)?;
    let goods = tx.sudo(|tx| carts::goods(tx, cart))?;
    let ids: Vec<i64> = goods.iter().map(|(id, _)| *id).collect();
    let marks = mark::of_all(tx, product::MODEL, &ids)?;
    let line = |(id, quantity): &(i64, Dec)| {
        Json::obj(vec![
            ("mark", words(marks.get(id).map_or("", |it| it.as_str()))),
            ("quantity", amount(*quantity)),
        ])
    };
    let version = tx.sudo(|tx| tx.int(carts::MODEL, cart, "version"))?;
    Ok(Json::obj(vec![
        ("cart", words(&mark)),
        ("version", Json::from(version)),
        ("lines", Json::Arr(goods.iter().map(line).collect())),
    ]))
}

/// The goods of the cart, if all of them may still be bought.
fn goods_of(tx: &mut Tx, me: &Me, cart: i64) -> Res<Vec<(i64, Dec)>> {
    let visible = visible(tx, me)?;
    let goods = tx.sudo(|tx| carts::goods(tx, cart))?;
    for (id, _) in &goods {
        if !tx.sudo(|tx| tx.matches(product::MODEL, *id, &visible))? {
            return Err(gone());
        }
    }
    if goods.is_empty() {
        return Err(gone());
    }
    Ok(goods)
}

fn gone() -> Error {
    Error::Conflict("더 팔지 않는 상품이 있습니다.".to_string())
}

/// The other modules explain themselves to us, with names that are nobody else's business.
fn inner(error: Error) -> Error {
    match error {
        Error::Storage(_) | Error::Bug(_) | Error::Overflow => error,
        other => {
            log("info", &format!("commerce: not ordered: {other}"));
            Error::Conflict("이대로는 주문할 수 없습니다. 담당자에게 문의하십시오.".to_string())
        }
    }
}

/// What the cart comes to with its taxes. An order is made and taken back, so it can't be another sum than that of the
/// order, and no number is used up.
pub(super) fn total(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    let cart = of_body(tx, me, body)?;
    let goods = goods_of(tx, me, cart)?;
    tx.sudo(|tx| {
        let before = tx.savepoint();
        let found = ours::make(tx, me, &goods, &Wish::default()).and_then(|(id, total)| {
            Ok(vec![
                ("untaxed", amount(tx.dec(order::MODEL, id, "untaxed")?)),
                ("tax", amount(tx.dec(order::MODEL, id, "tax")?)),
                ("total", amount(total)),
                (
                    "currency",
                    words(&tx.link_label(order::MODEL, id, "currency_id")?),
                ),
            ])
        });
        tx.rollback_to(before)?;
        let mut all = found.map_err(inner)?;
        all.push((
            "version",
            Json::from(tx.int(carts::MODEL, cart, "version")?),
        ));
        Ok(Json::obj(all))
    })
}

/// `"cart"`, its `"version"` and the `"total"` that the customer has seen. Another total makes no order and is told.
pub(super) fn place(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    let cart = of_body(tx, me, body)?;
    let version = body.int("version").map_err(|_| bad("version"))?;
    let seen = body.dec("total").map_err(|_| bad("total"))?;
    // An answer that got lost: whatever else has changed by now, this is their order.
    if let Some(made) = tx.sudo(|tx| tx.link(carts::MODEL, cart, "order_id"))? {
        return Ok(Json::obj(vec![("order", papers::order(tx, me, made)?)]));
    }
    if tx.sudo(|tx| tx.int(carts::MODEL, cart, "version"))? != version {
        return Err(Error::Conflict(
            "장바구니가 그 사이에 바뀌었습니다.".to_string(),
        ));
    }
    let wish = wish(tx, me, body)?;
    let goods = goods_of(tx, me, cart)?;
    let made = tx.sudo(|tx| {
        let before = tx.savepoint();
        let (made, total) = match ours::make(tx, me, &goods, &wish) {
            Ok(made) => made,
            Err(error) => {
                tx.rollback_to(before)?;
                return Err(inner(error));
            }
        };
        if total != seen {
            tx.rollback_to(before)?;
            return Ok(Err(total));
        }
        order::send(tx, made).map_err(inner)?;
        let vals = vals! { ours::ACCEPTED => tx.now(), ours::SUM => total };
        tx.write(order::MODEL, &[made], vals)?;
        tx.set(carts::MODEL, cart, "order_id", made)?;
        proof::placed(tx, me, made)?;
        if tx.flag(channel::MODEL, me.channel, "confirms_itself")? && has_prices(tx, made)? {
            // What can't be confirmed by itself waits for us, and the customer has ordered all the same.
            match tx.attempt(|tx| order::confirm(tx, made)) {
                Ok(()) => {}
                Err(error @ (Error::Storage(_) | Error::Bug(_))) => return Err(error),
                Err(error) => log("info", &format!("commerce: waits for us: {error}")),
            }
        }
        Ok(Ok(made))
    })?;
    match made {
        Ok(made) => Ok(Json::obj(vec![("order", papers::order(tx, me, made)?)])),
        Err(total) => Ok(Json::obj(vec![("changed", amount(total))])),
    }
}

fn wish(tx: &mut Tx, me: &Me, body: &Json) -> Res<Wish> {
    let reference = maybe(body, "reference")?.unwrap_or("").trim();
    if reference.chars().count() > LONGEST || reference.contains(char::is_control) {
        return Err(bad("reference"));
    }
    let address = match maybe(body, "address")? {
        Some(mark) => Some(own(tx, partner::MODEL, &places(me), mark)?),
        None => None,
    };
    Ok(Wish {
        reference: reference.to_string(),
        address,
    })
}

/// A price of nothing is one that somebody has forgotten.
fn has_prices(tx: &mut Tx, id: i64) -> Res<bool> {
    let free = field("order_id")
        .eq(id)
        .and(field("kind").eq("item"))
        .and(field("unit_price").le(Dec::ZERO));
    let total = tx.dec(order::MODEL, id, "total").map_err(|_| missing())?;
    Ok(total > Dec::ZERO && tx.count(line::MODEL, free)? == 0)
}

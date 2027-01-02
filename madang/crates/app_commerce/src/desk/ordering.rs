//! From the cart to the order. One cart makes one order at most, however often it is sent and whoever says yes to it.

use super::goods::{visible, wanted};
use super::{MOST, Spot, amount, bad, denied, maybe, own, papers, places, proof, words};
use crate::member::{self, Me};
use crate::order::{self as ours, Wish};
use crate::{cart as carts, channel, mark, quote};
use app_base::{partner, product, unit};
use app_sale::{credit, line, order};
use mbase::platform::log;
use mbase::{Dec, Error, Json, Res, Round};
use mkernel::*;

/// How long the number that they give an order may be.
const LONGEST: usize = 100;

fn buyer(me: &Me) -> Res<()> {
    if me.buys { Ok(()) } else { Err(denied()) }
}

pub(super) fn of_body(tx: &mut Tx, me: &Me, body: &Json) -> Res<i64> {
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
                if tx.text(carts::MODEL, id, carts::STATE)? == carts::ASKED {
                    return Err(waits());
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
        // A question tells no price before it is answered.
        let (name, found) = if is_asked_about(tx, made)? {
            ("quote", super::quotes::row(tx, me, made)?)
        } else {
            ("order", papers::order(tx, me, made)?)
        };
        fields.push((name.to_string(), found));
    }
    Ok(told)
}

fn told(tx: &mut Tx, cart: i64) -> Res<Json> {
    let mark = mark::of(tx, carts::MODEL, cart)?;
    let goods = tx.sudo(|tx| carts::goods(tx, cart))?;
    let (version, state) = tx.sudo(|tx| {
        Ok((
            tx.int(carts::MODEL, cart, "version")?,
            tx.text(carts::MODEL, cart, carts::STATE)?,
        ))
    })?;
    Ok(Json::obj(vec![
        ("cart", words(&mark)),
        ("waits", Json::from(state == carts::ASKED)),
        ("version", Json::from(version)),
        ("lines", lines(tx, &goods)?),
    ]))
}

/// What is in a cart, without any price.
pub(super) fn lines(tx: &mut Tx, goods: &[(i64, Dec)]) -> Res<Json> {
    let ids: Vec<i64> = goods.iter().map(|(id, _)| *id).collect();
    let marks = mark::of_all(tx, product::MODEL, &ids)?;
    tx.sudo(|tx| {
        let mut all = Vec::new();
        for (id, quantity) in goods {
            let unit = tx.link_label(product::MODEL, *id, "unit_id")?;
            all.push(Json::obj(vec![
                ("mark", words(marks.get(id).map_or("", |it| it.as_str()))),
                ("name", words(&tx.text(product::MODEL, *id, "full_name")?)),
                ("unit", words(&unit)),
                ("quantity", amount(*quantity)),
            ]));
        }
        Ok(Json::Arr(all))
    })
}

/// Whether what a cart has become is a question, and no order yet.
fn is_asked_about(tx: &mut Tx, order: i64) -> Res<bool> {
    tx.sudo(|tx| {
        let is_quote = !tx.text(order::MODEL, order, quote::STATE)?.is_empty();
        Ok(is_quote && quote::standing(tx, order)? != quote::Standing::Accepted)
    })
}

/// The goods of the cart, if all of them may still be bought.
pub(super) fn goods_of(tx: &mut Tx, me: &Me, cart: i64) -> Res<Vec<(i64, Dec)>> {
    let goods = tx.sudo(|tx| carts::goods(tx, cart))?;
    buyable(tx, me, &goods)?;
    Ok(goods)
}

pub(super) fn buyable(tx: &mut Tx, me: &Me, goods: &[(i64, Dec)]) -> Res<()> {
    let visible = visible(tx, me)?;
    for (id, _) in goods {
        if !tx.sudo(|tx| tx.matches(product::MODEL, *id, &visible))? {
            return Err(gone());
        }
    }
    if goods.is_empty() {
        Err(gone())
    } else {
        Ok(())
    }
}

fn waits() -> Error {
    Error::Conflict("승인을 기다리는 장바구니입니다. 고치려면 먼저 거두십시오.".to_string())
}

pub(super) fn moved() -> Error {
    Error::Conflict("장바구니가 그 사이에 바뀌었습니다.".to_string())
}

pub(super) fn needs_a_yes() -> Error {
    Error::Conflict("회사의 승인이 필요한 금액입니다. 승인을 올리십시오.".to_string())
}

fn gone() -> Error {
    Error::Conflict("더 팔지 않는 상품이 있습니다.".to_string())
}

/// The other modules explain themselves to us, with names that are nobody else's business.
pub(super) fn inner(error: Error) -> Error {
    match error {
        Error::Storage(_) | Error::Bug(_) | Error::Overflow => error,
        other => {
            log("info", &format!("commerce: not ordered: {other}"));
            Error::Conflict("이대로는 주문할 수 없습니다. 담당자에게 문의하십시오.".to_string())
        }
    }
}

/// What `told` makes of the order that the goods would be. It is made and taken back, so nothing can be another sum than that of
/// the order, and no number is used up.
pub(super) fn try_out<T, F: FnOnce(&mut Tx, i64, Dec) -> Res<T>>(
    tx: &mut Tx,
    me: &Me,
    goods: &[(i64, Dec)],
    wish: &Wish,
    told: F,
) -> Res<T> {
    tx.sudo(|tx| {
        let before = tx.savepoint();
        let found = ours::make(tx, me, goods, wish).and_then(|(id, total)| told(tx, id, total));
        tx.rollback_to(before)?;
        found.map_err(inner)
    })
}

/// What the cart comes to with its taxes, and whether they may order for that much without asking.
pub(super) fn total(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    let cart = of_body(tx, me, body)?;
    let goods = goods_of(tx, me, cart)?;
    let mut all = try_out(tx, me, &goods, &Wish::default(), |tx, id, _| {
        let mut all = papers::sums(tx, id)?;
        let total = credit::total(tx, id)?;
        all.push(("alone", Json::from(member::orders_alone(tx, me, total)?)));
        Ok(all)
    })?;
    let version = tx.sudo(|tx| tx.int(carts::MODEL, cart, "version"))?;
    all.push(("version", Json::from(version)));
    Ok(Json::obj(all))
}

/// A cart that is going to be sent.
pub(super) enum Plan {
    /// It is an order already.
    Made(i64),
    Ready(Box<Ready>),
}

pub(super) struct Ready {
    pub cart: i64,
    pub goods: Vec<(i64, Dec)>,
    pub wish: Wish,
    /// The total that they have seen.
    pub seen: Dec,
}

/// `"cart"`, its `"version"`, the `"total"` that the customer has seen, `"reference"` and `"address"`.
pub(super) fn plan(tx: &mut Tx, me: &Me, body: &Json) -> Res<Plan> {
    let cart = of_body(tx, me, body)?;
    let seen = body.dec("total").map_err(|_| bad("total"))?;
    // An answer that got lost: whatever else has changed by now, this is their order.
    if let Some(made) = tx.sudo(|tx| tx.link(carts::MODEL, cart, "order_id"))? {
        if is_asked_about(tx, made)? {
            return Err(Error::Conflict(
                "이미 견적을 요청한 장바구니입니다.".to_string(),
            ));
        }
        return Ok(Plan::Made(made));
    }
    check_version(tx, cart, body)?;
    Ok(Plan::Ready(Box::new(Ready {
        cart,
        wish: wish(tx, me, body)?,
        goods: goods_of(tx, me, cart)?,
        seen,
    })))
}

/// That it is the cart which they have seen, and that it waits for nobody.
pub(super) fn check_version(tx: &mut Tx, cart: i64, body: &Json) -> Res<()> {
    let version = body.int("version").map_err(|_| bad("version"))?;
    tx.sudo(|tx| {
        if tx.text(carts::MODEL, cart, carts::STATE)? == carts::ASKED {
            return Err(waits());
        }
        if tx.int(carts::MODEL, cart, "version")? != version {
            return Err(moved());
        }
        Ok(())
    })
}

/// Another total than that which they have seen makes no order and is told.
pub(super) fn place(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    let made = match plan(tx, me, body)? {
        Plan::Made(made) => Ok(made),
        Plan::Ready(it) => {
            let spot = Spot { asker: me, by: me };
            turn(tx, &spot, it.cart, &it.goods, it.seen, &it.wish)?
        }
    };
    match made {
        Ok(made) => Ok(Json::obj(vec![("order", papers::order(tx, me, made)?)])),
        Err(total) => Ok(Json::obj(vec![("changed", amount(total))])),
    }
}

/// The one way from a cart to an order. Whoever says yes to what they want themselves has to be allowed to do that alone;
/// for everybody else `approvals` has looked at whether they may. Gives the total if it isn't `seen`.
pub(super) fn turn(
    tx: &mut Tx,
    spot: &Spot,
    cart: i64,
    goods: &[(i64, Dec)],
    seen: Dec,
    wish: &Wish,
) -> Res<Result<i64, Dec>> {
    let is_asked = tx.sudo(|tx| tx.text(carts::MODEL, cart, carts::STATE))? == carts::ASKED;
    tx.sudo(|tx| {
        let before = tx.savepoint();
        let (made, total) = match ours::make(tx, spot.asker, goods, wish) {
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
        if !is_asked {
            let books = credit::total(tx, made).map_err(inner)?;
            if !member::orders_alone(tx, spot.by, books)? {
                tx.rollback_to(before)?;
                return Err(needs_a_yes());
            }
        }
        order::send(tx, made).map_err(inner)?;
        let other = (spot.by.id != spot.asker.id).then_some(spot.by.id);
        let vals =
            vals! { ours::ACCEPTED => tx.now(), ours::SUM => total, ours::APPROVER => other };
        tx.write(order::MODEL, &[made], vals)?;
        tx.set(carts::MODEL, cart, "order_id", made)?;
        proof::placed(tx, spot.by, made)?;
        confirm_if_it_may(tx, spot.by.channel, made)?;
        Ok(Ok(made))
    })
}

/// What can't be confirmed by itself waits for us, and the customer has ordered all the same.
pub(super) fn confirm_if_it_may(tx: &mut Tx, channel: i64, id: i64) -> Res<()> {
    if !tx.flag(channel::MODEL, channel, "confirms_itself")? || !ours::has_prices(tx, id)? {
        return Ok(());
    }
    if credit::would_exceed(tx, id)? {
        log("info", "commerce: waits for us: over the credit limit");
        return Ok(());
    }
    match tx.attempt(|tx| order::confirm(tx, id)) {
        Ok(()) => {}
        Err(error @ (Error::Storage(_) | Error::Bug(_))) => return Err(error),
        Err(error) => log("info", &format!("commerce: waits for us: {error}")),
    }
    Ok(())
}

pub(super) fn wish(tx: &mut Tx, me: &Me, body: &Json) -> Res<Wish> {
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

/// `{"mark"}` of an order: what of it can be ordered today, in the units of the cart, and the names of the rest.
pub(super) fn again(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    buyer(me)?;
    let mark = body.str("mark").map_err(|_| bad("mark"))?;
    let id = own(tx, order::MODEL, &papers::of_orders(me), mark)?;
    let visible = visible(tx, me)?;
    let (found, gone) = tx.sudo(|tx| {
        let items = field("order_id").eq(id).and(field("kind").eq("item"));
        let (mut found, mut gone): (Vec<(i64, Dec)>, Vec<Json>) = (Vec::new(), Vec::new());
        for item in tx.search(line::MODEL, items)? {
            let quantity = tx.dec(line::MODEL, item, "quantity")?;
            let Some(product) = tx.link(line::MODEL, item, "product_id")? else {
                continue;
            };
            if !quantity.is_positive() {
                continue;
            }
            let from = tx.link(line::MODEL, item, "unit_id")?;
            let to = tx.link(product::MODEL, product, "unit_id")?;
            let quantity = match (from, to) {
                (Some(from), Some(to)) if from != to => {
                    unit::convert(tx, quantity, from, to, Round::Up)?
                }
                _ => quantity,
            };
            let is_new = !found.iter().any(|(known, _)| *known == product);
            if !tx.matches(product::MODEL, product, &visible)? || (is_new && found.len() >= MOST) {
                let name = words(&tx.link_label(line::MODEL, item, "product_id")?);
                if !gone.contains(&name) {
                    gone.push(name);
                }
            } else if let Some((_, sum)) = found.iter_mut().find(|(known, _)| *known == product) {
                *sum = sum.add(quantity)?;
            } else {
                found.push((product, quantity));
            }
        }
        Ok((found, gone))
    })?;
    Ok(Json::obj(vec![
        ("lines", lines(tx, &found)?),
        ("gone", Json::Arr(gone)),
    ]))
}

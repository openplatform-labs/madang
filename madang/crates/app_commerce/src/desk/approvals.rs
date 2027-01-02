//! What needs the yes of somebody else at their own company: a cart, or a quotation that somebody wants to accept. Whoever
//! asked and whoever decides see the same, and the price that counts is the one of now.

use super::ordering::{self, Plan};
use super::{
    Spot, amount, bad, denied, mark_of, maybe, moment, own, page, papers, quotes, rows, said, words,
};
use crate::member::{self, Me};
use crate::order::Wish;
use crate::{cart as carts, mark};
use app_base::{partner, product};
use app_sale::order;
use mbase::{Dec, Error, Json, Res};
use mkernel::*;

fn buyer(me: &Me) -> Res<()> {
    if me.buys { Ok(()) } else { Err(denied()) }
}

/// Theirs, and for those who decide also what waits for them or was decided. What was taken back is a cart again, and nobody
/// else's business.
fn seen(me: &Me) -> Domain {
    let all = carts::asked(me).and(field(carts::STATE).ne(carts::OPEN));
    if me.approves {
        all
    } else {
        all.and(field("member_id").eq(me.id))
    }
}

/// How many wait for this one.
pub(super) fn count(tx: &mut Tx, me: &Me) -> Res<i64> {
    if !me.approves {
        return Ok(0);
    }
    let mut count = 0i64;
    for id in tx.search(carts::MODEL, carts::waiting(me))? {
        if let Some(asker) = tx.link(carts::MODEL, id, "member_id")?
            && member::may_decide(tx, me, asker)?
        {
            count = count.saturating_add(1);
        }
    }
    Ok(count)
}

/// `{"cart", "version", "total", "reference", "address", "words"}`, or `{"quote", "seal", "words"}`.
pub(super) fn ask(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    buyer(me)?;
    if !tx.sudo(|tx| member::has_approver(tx, me))? {
        return Err(Error::Conflict(
            "승인할 수 있는 다른 사람이 없습니다. 회사의 관리자나 담당자에게 문의하십시오."
                .to_string(),
        ));
    }
    let text = said(body, "words")?;
    let done = || Ok(Json::obj(vec![("asked", Json::from(true))]));
    if maybe(body, "quote")?.is_some() {
        let id = quotes::of_body(tx, me, body, "quote")?;
        let seal = body.str("seal").map_err(|_| bad("seal"))?;
        return tx.sudo(|tx| match quotes::check(tx, id, seal)? {
            Err(total) => Ok(changed(total)),
            Ok(()) => {
                let asked = carts::Asked {
                    total: tx.dec(order::MODEL, id, "total")?,
                    reference: "",
                    address: None,
                    words: &text,
                };
                carts::ask_for_quote(tx, me, id, &asked)?;
                done()
            }
        });
    }
    let plan = ordering::plan(tx, me, body)?;
    let total = match &plan {
        Plan::Made(_) => {
            return Err(Error::Conflict("이미 주문한 장바구니입니다.".to_string()));
        }
        Plan::Ready(ready) => {
            let total = ordering::try_out(tx, me, &ready.goods, &ready.wish, |_, _, it| Ok(it))?;
            if total != ready.seen {
                return Ok(changed(total));
            }
            total
        }
    };
    if let Plan::Ready(ready) = plan {
        let asked = carts::Asked {
            total,
            reference: &ready.wish.reference,
            address: ready.wish.address,
            words: &text,
        };
        tx.sudo(|tx| carts::ask(tx, me, ready.cart, &asked))?;
    }
    done()
}

fn changed(total: Dec) -> Json {
    Json::obj(vec![("changed", amount(total))])
}

fn row(tx: &mut Tx, me: &Me, id: i64) -> Res<Json> {
    let mark = mark::of(tx, carts::MODEL, id)?;
    tx.sudo(|tx| {
        let model = carts::MODEL;
        let asker = tx.link(model, id, "member_id")?;
        let is_own = asker == Some(me.id);
        let is_done = tx.link(model, id, "order_id")?.is_some();
        let state = tx.text(model, id, carts::STATE)?;
        let waits = state == carts::ASKED && !is_done;
        let may_decide = match asker {
            Some(asker) => waits && member::may_decide(tx, me, asker)?,
            None => false,
        };
        let label = match state.as_str() {
            _ if is_done => "승인함",
            carts::ASKED => "승인을 기다림",
            carts::RETURNED => "돌려보냄",
            _ => "거둠",
        };
        let quote = tx.text(model, id, "quote_id.name")?;
        Ok(Json::obj(vec![
            ("cart", words(&mark)),
            (
                "person",
                words(&tx.text(model, id, "member_id.partner_id.name")?),
            ),
            ("asked", moment(tx, model, id, "asked_at")?),
            ("total", amount(tx.dec(model, id, "asked_total")?)),
            ("state", words(label)),
            ("reference", words(&tx.text(model, id, "reference")?)),
            ("words", words(&tx.text(model, id, "words")?)),
            ("answer", words(&tx.text(model, id, "answer")?)),
            (
                "decider",
                words(&tx.text(model, id, "decider_id.partner_id.name")?),
            ),
            ("quote", words(&quote)),
            ("is_own", Json::from(is_own)),
            ("may_decide", Json::from(may_decide)),
            (
                "may_take_back",
                Json::from(is_own && !is_done && state != carts::OPEN),
            ),
        ]))
    })
}

pub(super) fn all(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    buyer(me)?;
    let (ids, has_more) = page(tx, carts::MODEL, seen(me), "asked_at desc, id desc", body)?;
    let mut found = Vec::new();
    for id in ids {
        found.push(row(tx, me, id)?);
    }
    Ok(rows(found, has_more))
}

fn of_body(tx: &mut Tx, me: &Me, body: &Json) -> Res<i64> {
    buyer(me)?;
    let mark = body.str("cart").map_err(|_| bad("cart"))?;
    own(tx, carts::MODEL, &seen(me), mark)
}

/// Who has asked, if they may still order.
fn asker(tx: &mut Tx, me: &Me, id: i64) -> Res<Option<Me>> {
    tx.sudo(|tx| {
        let found = match tx.link(carts::MODEL, id, "member_id")? {
            Some(asker) => member::of(tx, asker, me.channel)?,
            None => None,
        };
        // Their person may have gone to another customer since.
        Ok(found.filter(|it| it.buys && it.customer == me.customer && it.company == me.company))
    })
}

fn left() -> Error {
    Error::Conflict("올린 사람의 계정으로 더는 주문할 수 없습니다. 돌려보내십시오.".to_string())
}

/// `{"cart"}`. What it would come to now, and why it can't be ordered if that is so.
pub(super) fn one(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    let id = of_body(tx, me, body)?;
    let told = row(tx, me, id)?;
    let (made, quote, version, address) = tx.sudo(|tx| {
        Ok((
            tx.link(carts::MODEL, id, "order_id")?,
            tx.link(carts::MODEL, id, carts::QUOTE)?,
            tx.int(carts::MODEL, id, "version")?,
            tx.link(carts::MODEL, id, "address_id")?,
        ))
    })?;
    let mut all = vec![("request", told), ("version", Json::from(version))];
    if let Some(made) = made {
        all.push(("order", words(&mark_of(tx, order::MODEL, Some(made))?)));
        return Ok(Json::obj(all));
    }
    if let Some(quote) = quote {
        all.push(("quote", words(&mark_of(tx, order::MODEL, Some(quote))?)));
        all.extend(quotes::contents(tx, quote)?);
        return Ok(Json::obj(all));
    }
    if let Some(address) = address {
        let text = tx.sudo(|tx| tx.text(partner::MODEL, address, "address"))?;
        all.push(("address", words(&text)));
    }
    let goods = tx.sudo(|tx| carts::goods(tx, id))?;
    let ids: Vec<i64> = goods.iter().map(|(id, _)| *id).collect();
    let marks = mark::of_all(tx, product::MODEL, &ids)?;
    let wish = Wish {
        address,
        ..Wish::default()
    };
    let counted = match asker(tx, me, id)? {
        None => Err(left()),
        Some(asker) => match ordering::buyable(tx, &asker, &goods) {
            Ok(()) => ordering::try_out(tx, &asker, &goods, &wish, |tx, id, _| {
                let mut all = papers::sums(tx, id)?;
                all.push(("lines", papers::lines(tx, id, true, Some(&marks))?));
                Ok(all)
            }),
            Err(error) => Err(error),
        },
    };
    match counted {
        Ok(counted) => all.extend(counted),
        Err(Error::Conflict(why)) => {
            all.push(("problem", words(&why)));
            all.push(("lines", ordering::lines(tx, &goods)?));
        }
        Err(error) => return Err(error),
    }
    Ok(Json::obj(all))
}

/// That it waits, and that `me` may decide. Whoever asked can't say yes themselves, unless their company wants it so.
fn decidable(tx: &mut Tx, me: &Me, id: i64) -> Res<()> {
    tx.sudo(|tx| {
        let is_waiting = tx.text(carts::MODEL, id, carts::STATE)? == carts::ASKED
            && tx.link(carts::MODEL, id, "order_id")?.is_none();
        let asker = tx.link(carts::MODEL, id, "member_id")?;
        if !me.approves {
            return Err(denied());
        }
        if !is_waiting {
            return Err(Error::Conflict(
                "더는 승인을 기다리지 않습니다.".to_string(),
            ));
        }
        match asker {
            Some(asker) if member::may_decide(tx, me, asker)? => Ok(()),
            _ => Err(Error::Access(
                "자기가 올린 것은 다른 사람이 승인해야 합니다.".to_string(),
            )),
        }
    })
}

/// `{"cart", "version", "total"}`, and for a quotation `"seal"` instead of the version. Another total makes no order and is told.
pub(super) fn accept(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    let id = of_body(tx, me, body)?;
    if !me.approves {
        return Err(denied());
    }
    // Somebody else was faster, or the answer got lost: there is one order, and this is it.
    if let Some(made) = tx.sudo(|tx| tx.link(carts::MODEL, id, "order_id"))? {
        return Ok(Json::obj(vec![("order", papers::order(tx, me, made)?)]));
    }
    decidable(tx, me, id)?;
    let asker = asker(tx, me, id)?.ok_or_else(left)?;
    let quote = tx.sudo(|tx| tx.link(carts::MODEL, id, carts::QUOTE))?;
    let made = match quote {
        Some(quote) => {
            let seal = body.str("seal").map_err(|_| bad("seal"))?;
            tx.sudo(|tx| quotes::agree(tx, me, quote, seal))?
                .map(|()| quote)
        }
        None => {
            let version = body.int("version").map_err(|_| bad("version"))?;
            let seen = body.dec("total").map_err(|_| bad("total"))?;
            let goods = tx.sudo(|tx| {
                if tx.int(carts::MODEL, id, "version")? != version {
                    return Err(ordering::moved());
                }
                carts::goods(tx, id)
            })?;
            ordering::buyable(tx, &asker, &goods)?;
            let wish = tx.sudo(|tx| {
                Ok(Wish {
                    reference: tx.text(carts::MODEL, id, "reference")?,
                    address: tx.link(carts::MODEL, id, "address_id")?,
                })
            })?;
            let spot = Spot {
                asker: &asker,
                by: me,
            };
            ordering::turn(tx, &spot, id, &goods, seen, &wish)?
        }
    };
    match made {
        Ok(made) => {
            tx.sudo(|tx| {
                let vals = vals! { "order_id" => made, "decider_id" => me.id };
                tx.write(carts::MODEL, &[id], vals)
            })?;
            Ok(Json::obj(vec![("order", papers::order(tx, me, made)?)]))
        }
        Err(total) => Ok(changed(total)),
    }
}

/// `{"cart", "words"}`
pub(super) fn send_back(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    let id = of_body(tx, me, body)?;
    let text = said(body, "words")?;
    decidable(tx, me, id)?;
    tx.sudo(|tx| {
        let vals = vals! {
            carts::STATE => carts::RETURNED, "decider_id" => me.id, "answer" => text,
        };
        tx.write(carts::MODEL, &[id], vals)
    })?;
    Ok(Json::obj(vec![("request", row(tx, me, id)?)]))
}

/// `{"cart"}` of their own, which is an open cart again afterwards.
pub(super) fn take_back(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    buyer(me)?;
    let mark = body.str("cart").map_err(|_| bad("cart"))?;
    let mine = carts::asked(me).and(field("member_id").eq(me.id));
    let id = own(tx, carts::MODEL, &mine, mark)?;
    tx.sudo(|tx| {
        if tx.link(carts::MODEL, id, "order_id")?.is_some() {
            return Err(Error::Conflict("이미 승인되어 주문했습니다.".to_string()));
        }
        if tx.link(carts::MODEL, id, carts::QUOTE)?.is_some() {
            return tx.delete(carts::MODEL, &[id]);
        }
        tx.set(carts::MODEL, id, carts::STATE, carts::OPEN)
    })?;
    Ok(Json::obj(vec![("cart", words(mark))]))
}

/// The quotation was accepted in another way, or is none any more.
pub(super) fn settle_for_quote(tx: &mut Tx, id: i64, is_accepted: bool) -> Res<()> {
    let about = field(carts::QUOTE)
        .eq(id)
        .and(field(carts::STATE).eq(carts::ASKED))
        .and(field("order_id").is_empty());
    let all = tx.search(carts::MODEL, about)?;
    if is_accepted {
        return tx.write(carts::MODEL, &all, vals! { "order_id" => id });
    }
    tx.delete(carts::MODEL, &all)
}

/// Whether somebody at their company has asked for a yes to this quotation.
pub(super) fn is_waited_for(tx: &mut Tx, me: &Me, quote: i64) -> Res<bool> {
    let about = carts::waiting(me).and(field(carts::QUOTE).eq(quote));
    Ok(tx.count(carts::MODEL, about)? > 0)
}

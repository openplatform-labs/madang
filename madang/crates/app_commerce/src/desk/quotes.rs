//! Asking for prices, talking about them, and saying yes or no to what we have answered.

use super::{
    amount, approvals, bad, day, denied, moment, ordering, own, page, papers, proof, rows, said,
    words,
};
use crate::channel::{self, TAKES_QUOTES};
use crate::member::{self, Me};
use crate::order::{self as ours, ACCEPTED, APPROVER, MEMBER, SUM};
use crate::quote::{self, STATE, Standing, WORD, Who};
use crate::{cart as carts, mark};
use app_sale::{credit, order};
use mbase::{Dec, Error, Json, Res};
use mkernel::*;

fn buyer(me: &Me) -> Res<()> {
    if me.buys { Ok(()) } else { Err(denied()) }
}

/// What anybody at their company has asked for here.
fn of_quotes(me: &Me) -> Domain {
    field("commercial_id")
        .eq(me.customer)
        .and(field("company_id").eq(me.company))
        .and(field(ours::CHANNEL).eq(me.channel))
        .and(field(STATE).is_set())
}

pub(super) fn of_body(tx: &mut Tx, me: &Me, body: &Json, name: &str) -> Res<i64> {
    let mark = body.str(name).map_err(|_| bad(name))?;
    own(tx, order::MODEL, &of_quotes(me), mark)
}

pub(super) fn are_taken(tx: &mut Tx, me: &Me) -> Res<bool> {
    Ok(me.buys && tx.sudo(|tx| tx.flag(channel::MODEL, me.channel, TAKES_QUOTES))?)
}

/// `{"cart", "version", "reference", "address", "words"}`. The cart becomes the request, once.
pub(super) fn ask(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    buyer(me)?;
    let text = said(body, "words")?;
    let cart = ordering::of_body(tx, me, body)?;
    if let Some(made) = tx.sudo(|tx| tx.link(carts::MODEL, cart, "order_id"))? {
        if tx.sudo(|tx| tx.text(order::MODEL, made, STATE))?.is_empty() {
            return Err(Error::Conflict("이미 주문한 장바구니입니다.".to_string()));
        }
        return one_of(tx, me, made);
    }
    if !are_taken(tx, me)? {
        return Err(Error::Conflict(
            "이 사이트에서는 견적을 받지 않습니다. 담당자에게 문의하십시오.".to_string(),
        ));
    }
    ordering::check_version(tx, cart, body)?;
    let wish = ordering::wish(tx, me, body)?;
    let goods = ordering::goods_of(tx, me, cart)?;
    let made = tx.sudo(|tx| {
        let before = tx.savepoint();
        match ours::make(tx, me, &goods, &wish) {
            Ok((made, _)) => {
                tx.set(carts::MODEL, cart, "order_id", made)?;
                quote::begin(tx, made, me.id, &text)?;
                Ok(made)
            }
            Err(error) => {
                tx.rollback_to(before)?;
                Err(ordering::inner(error))
            }
        }
    })?;
    one_of(tx, me, made)
}

pub(super) fn row(tx: &mut Tx, me: &Me, id: i64) -> Res<Json> {
    let mark = mark::of(tx, order::MODEL, id)?;
    tx.sudo(|tx| {
        let standing = quote::standing(tx, id)?;
        let mut all = vec![
            ("mark", words(&mark)),
            ("name", words(&tx.text(order::MODEL, id, "name")?)),
            ("date", day(tx, order::MODEL, id, "date")?),
            ("state", words(standing.label())),
            (
                "person",
                words(&tx.text(order::MODEL, id, &format!("{MEMBER}.partner_id.name"))?),
            ),
            (
                "reference",
                words(&tx.text(order::MODEL, id, "customer_ref")?),
            ),
            ("is_order", Json::from(standing == Standing::Accepted)),
        ];
        if me.sees_prices && standing.has_prices() {
            all.push(("until", day(tx, order::MODEL, id, "valid_until")?));
            all.push(("total", amount(tx.dec(order::MODEL, id, "total")?)));
            all.push((
                "currency",
                words(&tx.link_label(order::MODEL, id, "currency_id")?),
            ));
        }
        Ok(Json::obj(all))
    })
}

pub(super) fn all(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    buyer(me)?;
    let (ids, has_more) = page(tx, order::MODEL, of_quotes(me), "id desc", body)?;
    let mut found = Vec::new();
    for id in ids {
        found.push(row(tx, me, id)?);
    }
    Ok(rows(found, has_more))
}

pub(super) fn one(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    buyer(me)?;
    let id = of_body(tx, me, body, "mark")?;
    one_of(tx, me, id)
}

/// The goods, and once we have answered the prices with the seal that a yes has to come with.
pub(super) fn contents(tx: &mut Tx, id: i64) -> Res<Vec<(&'static str, Json)>> {
    tx.sudo(|tx| {
        let standing = quote::standing(tx, id)?;
        let sees = standing.has_prices();
        let address = tx.text(order::MODEL, id, "delivery_partner_id.address")?;
        let mut all = vec![
            ("address", words(&address)),
            ("lines", papers::lines(tx, id, sees, None)?),
        ];
        if sees {
            all.extend(papers::sums(tx, id)?);
            all.push(("note", words(&tx.text(order::MODEL, id, "note")?)));
            all.push(("terms", words(&tx.link_label(order::MODEL, id, "term_id")?)));
        }
        if standing == Standing::Theirs {
            all.push(("seal", words(&quote::answered(tx, id)?)));
        } else {
            all.push(("problem", words(why_not(standing))));
        }
        Ok(all)
    })
}

fn one_of(tx: &mut Tx, me: &Me, id: i64) -> Res<Json> {
    let mut all = vec![("quote", row(tx, me, id)?)];
    all.extend(contents(tx, id)?);
    tx.sudo(|tx| {
        let is_open = quote::standing(tx, id)? == Standing::Theirs;
        let mut said = Vec::new();
        for word in tx.search(WORD, field("order_id").eq(id))? {
            let by_us = tx.text(WORD, word, "side")? == "us";
            let who = if by_us {
                "담당자".to_string()
            } else {
                tx.text(WORD, word, "member_id.partner_id.name")?
            };
            let total = tx.dec(WORD, word, "total")?;
            said.push(Json::obj(vec![
                ("who", words(&who)),
                ("at", moment(tx, WORD, word, "at")?),
                ("text", words(&tx.text(WORD, word, "text")?)),
                ("total", if by_us { amount(total) } else { Json::Null }),
            ]));
        }
        let waits = approvals::is_waited_for(tx, me, id)?;
        let alone = is_open && may_alone(tx, me, id)?;
        all.push(("words", Json::Arr(said)));
        all.push(("open", Json::from(is_open)));
        all.push(("waits", Json::from(waits)));
        all.push(("alone", Json::from(alone)));
        Ok(Json::obj(all))
    })
}

fn may_alone(tx: &mut Tx, me: &Me, id: i64) -> Res<bool> {
    let total = credit::total(tx, id).map_err(ordering::inner)?;
    member::orders_alone(tx, me, total)
}

fn why_not(standing: Standing) -> &'static str {
    match standing {
        Standing::Theirs => "",
        Standing::Ours => "담당자가 답을 준비하고 있습니다.",
        Standing::Late => "견적의 유효 기한이 지났습니다. 다시 물어 주십시오.",
        Standing::Accepted => "이미 수락한 견적입니다.",
        Standing::Declined => "거절한 견적입니다.",
        Standing::Cancelled => "취소된 견적입니다.",
    }
}

/// Whether `seal` is that of our last answer and nothing has moved since. Otherwise the total of the new one.
pub(super) fn check(tx: &mut Tx, id: i64, seal: &str) -> Res<Result<(), Dec>> {
    let standing = quote::standing(tx, id)?;
    if standing != Standing::Theirs {
        return Err(Error::Conflict(why_not(standing).to_string()));
    }
    if quote::answered(tx, id)? != seal {
        return Ok(Err(tx.dec(order::MODEL, id, "total")?));
    }
    Ok(Ok(()))
}

/// The yes of `me`, who may say it. Who calls this has looked at that.
pub(super) fn agree(tx: &mut Tx, me: &Me, id: i64, seal: &str) -> Res<Result<(), Dec>> {
    if let Err(total) = check(tx, id, seal)? {
        return Ok(Err(total));
    }
    let asked_by_me = tx.link(order::MODEL, id, MEMBER)? == Some(me.id);
    let vals = vals! {
        STATE => quote::ACCEPTED,
        ACCEPTED => tx.now(),
        SUM => tx.dec(order::MODEL, id, "total")?,
        APPROVER => (!asked_by_me).then_some(me.id),
    };
    tx.write(order::MODEL, &[id], vals)?;
    quote::close(tx, id)?;
    proof::placed(tx, me, id)?;
    ordering::confirm_if_it_may(tx, me.channel, id)?;
    Ok(Ok(()))
}

/// `{"mark", "seal"}`
pub(super) fn accept(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    buyer(me)?;
    let id = of_body(tx, me, body, "mark")?;
    let seal = body.str("seal").map_err(|_| bad("seal"))?;
    let told = tx.sudo(|tx| {
        // An answer that got lost.
        if quote::standing(tx, id)? == Standing::Accepted {
            return Ok(Ok(()));
        }
        if let Err(total) = check(tx, id, seal)? {
            return Ok(Err(total));
        }
        if !may_alone(tx, me, id)? {
            return Err(ordering::needs_a_yes());
        }
        let agreed = agree(tx, me, id, seal)?;
        approvals::settle_for_quote(tx, id, true)?;
        Ok(agreed)
    })?;
    match told {
        Ok(()) => Ok(Json::obj(vec![("order", papers::order(tx, me, id)?)])),
        Err(total) => Ok(Json::obj(vec![("changed", amount(total))])),
    }
}

/// `{"mark", "words"}`. Another question, so it is our turn again.
pub(super) fn say(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    talk(tx, me, body, false)
}

/// `{"mark", "words"}`
pub(super) fn decline(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    talk(tx, me, body, true)
}

fn talk(tx: &mut Tx, me: &Me, body: &Json, is_no: bool) -> Res<Json> {
    buyer(me)?;
    let id = of_body(tx, me, body, "mark")?;
    let text = said(body, "words")?;
    if text.is_empty() && !is_no {
        return Err(Error::Invalid("물을 말을 적으십시오.".to_string()));
    }
    tx.sudo(|tx| {
        let standing = quote::standing(tx, id)?;
        if matches!(
            standing,
            Standing::Accepted | Standing::Declined | Standing::Cancelled
        ) {
            return Err(Error::Conflict(why_not(standing).to_string()));
        }
        approvals::settle_for_quote(tx, id, false)?;
        quote::say(tx, id, Who::Customer(me.id), &text, None)?;
        if is_no {
            tx.set(order::MODEL, id, STATE, quote::DECLINED)?;
            return order::cancel(tx, id).map_err(ordering::inner);
        }
        quote::reopen(tx, id)
    })?;
    one_of(tx, me, id)
}

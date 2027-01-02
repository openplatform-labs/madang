//! What was agreed on, as the customer may read it, say yes to it and take it home. Only for those who see prices, since all
//! of it is full of them.

use super::{bad, denied, maybe, missing, own, papers, words};
use crate::evidence::{self, Kind, file, sign, watch};
use crate::member::Me;
use crate::{key, mark, refuse};
use app_sale::order;
use app_stock::transfer;
use mbase::{Json, Res};
use mkernel::*;

/// The evidence of the documents that they may see, and of no other.
fn of_evidence(me: &Me) -> Domain {
    let quoted = field("kind").is_in([Kind::Quote.code(), Kind::Order.code()]);
    field("company_id")
        .eq(me.company)
        .and(field("customer_id").eq(me.customer))
        .and(
            quoted
                .and(field("order_id").any(papers::of_orders(me)))
                .or(field("transfer_id").any(papers::of_shipments(me)))
                .or(field("entry_id").any(papers::of_invoices(me))),
        )
}

fn check(me: &Me) -> Res<()> {
    if me.sees_prices {
        Ok(())
    } else {
        Err(denied())
    }
}

/// All that belongs to one order, from the first to the last.
fn of_order(tx: &mut Tx, me: &Me, body: &Json) -> Res<(i64, Vec<i64>)> {
    let mark = body.str("order").map_err(|_| bad("order"))?;
    let id = own(tx, order::MODEL, &papers::of_orders(me), mark)?;
    let of_it = field("order_id").eq(id).or(field("more_order_ids").eq(id));
    let query = Query::new(of_evidence(me).and(of_it)).order("no");
    Ok((id, tx.sudo(|tx| tx.page(evidence::MODEL, &query))?))
}

/// `{"order"}`
pub(super) fn of_one_order(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    check(me)?;
    let (_, ids) = of_order(tx, me, body)?;
    let mut all = Vec::new();
    for id in ids {
        all.push(row(tx, me, id)?);
    }
    Ok(Json::obj(vec![("rows", Json::Arr(all))]))
}

/// The mark of what the customer has said about a shipment, if they have.
pub(super) fn of_shipment(tx: &mut Tx, id: i64) -> Res<Json> {
    let told = field("transfer_id")
        .eq(id)
        .and(field("kind").eq(Kind::Delivery.code()))
        .and(field("is_latest").eq(true));
    match tx.find(evidence::MODEL, told)? {
        Some(made) => Ok(words(&mark::of(tx, evidence::MODEL, made)?)),
        None => Ok(Json::Null),
    }
}

fn row(tx: &mut Tx, me: &Me, id: i64) -> Res<Json> {
    let mark = mark::of(tx, evidence::MODEL, id)?;
    tx.sudo(|tx| {
        let model = evidence::MODEL;
        let may_sign = me.buys && sign::is_open(tx, id)?;
        let agreement = tx.text(model, id, "agreement")?;
        let at = tx.datetime(model, id, "made")?;
        let made = match at {
            Some(at) => words(&at.korean_in(tx.zone())),
            None => Json::Null,
        };
        Ok(Json::obj(vec![
            ("mark", words(&mark)),
            ("kind", words(evidence::kind_of(tx, id)?.label())),
            ("number", words(&tx.text(model, id, "number")?)),
            ("edition", Json::from(tx.int(model, id, "edition")?)),
            ("is_latest", Json::from(tx.flag(model, id, "is_latest")?)),
            ("reason", words(&tx.text(model, id, "reason")?)),
            ("made", made),
            ("agreement", words(&agreement)),
            ("state", words(sign::label(&agreement))),
            ("may_sign", Json::from(may_sign)),
        ]))
    })
}

/// `{"mark"}`. The bytes, which the browser hashes itself, and the keys that this person could sign with.
pub(super) fn one(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    check(me)?;
    let id = of_body(tx, me, body)?;
    told(tx, me, id)
}

fn of_body(tx: &mut Tx, me: &Me, body: &Json) -> Res<i64> {
    let mark = body.str("mark").map_err(|_| bad("mark"))?;
    own(tx, evidence::MODEL, &of_evidence(me), mark)
}

fn told(tx: &mut Tx, me: &Me, id: i64) -> Res<Json> {
    let row = row(tx, me, id)?;
    tx.sudo(|tx| {
        let mut keys = Vec::new();
        for own in key::of_member(tx, me.id)? {
            keys.push(Json::obj(vec![
                (
                    "credential",
                    words(&tx.text(key::MODEL, own, "credential")?),
                ),
                ("place", words(&tx.text(key::MODEL, own, "place")?)),
            ]));
        }
        let order = match tx.link(evidence::MODEL, id, "order_id")? {
            Some(order) => words(&mark::of(tx, order::MODEL, order)?),
            None => Json::Null,
        };
        Ok(Json::obj(vec![
            ("evidence", row),
            ("order", order),
            ("text", words(&tx.text(evidence::MODEL, id, "text")?)),
            ("hash", words(&tx.text(evidence::MODEL, id, "hash")?)),
            ("keys", Json::Arr(keys)),
        ]))
    })
}

/// `{"mark", "hash"}`, and with a key also `"credential"`, `"device"`, `"client"` and `"signature"`. The hash is of what the
/// customer has read: if there is another edition by now, they haven't read that.
pub(super) fn agree(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    check(me)?;
    if !me.buys {
        return Err(denied());
    }
    let id = of_body(tx, me, body)?;
    let seen = body.str("hash").map_err(|_| bad("hash"))?;
    let credential = maybe(body, "credential")?;
    tx.sudo(|tx| {
        if tx.text(evidence::MODEL, id, "hash")? != seen || !sign::is_open(tx, id)? {
            return Err(mbase::Error::Conflict(
                "그 사이에 내용이 바뀌었습니다. 새 판을 읽고 다시 확인해 주십시오.".to_string(),
            ));
        }
        let Some(credential) = credential else {
            return sign::click(tx, id, me.id);
        };
        let signed = sign::Signed {
            credential,
            device: body.str("device").map_err(|_| bad("device"))?,
            client: body.str("client").map_err(|_| bad("client"))?,
            signature: body.str("signature").map_err(|_| bad("signature"))?,
        };
        sign::with_key(tx, id, me.id, &signed)
    })?;
    told(tx, me, id)
}

/// `{"order"}`. Everything of this order that they may see, to keep and to have checked by anybody.
pub(super) fn bundle(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    check(me)?;
    let (id, ids) = of_order(tx, me, body)?;
    if ids.is_empty() {
        return Err(missing());
    }
    tx.sudo(|tx| {
        Ok(Json::obj(vec![
            ("name", words(&tx.text(order::MODEL, id, "name")?)),
            ("file", file::bundle(tx, &ids)?),
        ]))
    })
}

/// `{"mark"}` of a shipment that they have got.
pub(super) fn receive(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    check(me)?;
    if !me.buys {
        return Err(denied());
    }
    let mark = body.str("mark").map_err(|_| bad("mark"))?;
    let id = own(tx, transfer::MODEL, &papers::of_shipments(me), mark)?;
    let made = tx.sudo(|tx| {
        let made = evidence::note(tx, Kind::Delivery, id, "")?.ok_or_else(off)?;
        sign::click(tx, made, me.id)?;
        Ok(made)
    })?;
    told(tx, me, made)
}

fn off() -> mbase::Error {
    refuse("지금은 이 사이트에서 확인을 받지 않습니다.")
}

/// The evidence of what the customer has just sent, and their word that they have sent it.
pub(super) fn placed(tx: &mut Tx, me: &Me, id: i64) -> Res<()> {
    if let Some(made) = evidence::note(tx, Kind::Quote, id, "")? {
        sign::click(tx, made, me.id)?;
    }
    Ok(())
}

/// The keys of all people of this customer: whoever finds one that nobody there has made has to say so.
pub(super) fn keys(tx: &mut Tx, me: &Me) -> Res<Json> {
    tx.sudo(|tx| {
        let theirs = field("member_id.customer_id")
            .eq(me.customer)
            .and(field("company_id").eq(me.company));
        let mut all = Vec::new();
        for id in tx.search(key::MODEL, theirs)? {
            let made = tx.datetime(key::MODEL, id, "made")?;
            let own = tx.link(key::MODEL, id, "member_id")? == Some(me.id);
            all.push(Json::obj(vec![
                ("mark", words(&mark::of(tx, key::MODEL, id)?)),
                (
                    "person",
                    words(&tx.text(key::MODEL, id, "member_id.partner_id.name")?),
                ),
                ("print", words(&tx.text(key::MODEL, id, "print")?)),
                ("place", words(&tx.text(key::MODEL, id, "place")?)),
                (
                    "made",
                    made.map_or(Json::Null, |at| words(&at.korean_in(tx.zone()))),
                ),
                ("is_own", Json::from(own)),
                (
                    "is_used",
                    Json::from(tx.text(key::MODEL, id, "state")? == key::USED),
                ),
            ]));
        }
        Ok(Json::obj(vec![
            ("on", Json::from(watch::is_on(tx, me.company)?)),
            ("rows", Json::Arr(all)),
        ]))
    })
}

/// `{"algorithm", "public", "credential", "place"}`. The program has asked for the password right before.
pub(super) fn new_key(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    if !me.buys || !me.sees_prices {
        return Err(denied());
    }
    let claim = key::Claim {
        algorithm: body.str("algorithm").map_err(|_| bad("algorithm"))?,
        public: body.str("public").map_err(|_| bad("public"))?,
        credential: body.str("credential").map_err(|_| bad("credential"))?,
        place: body.str("place").map_err(|_| bad("place"))?,
    };
    tx.sudo(|tx| {
        if !watch::is_on(tx, me.company)? {
            return Err(off());
        }
        let made = key::add(tx, me.company, me.id, &claim)?;
        evidence::tell_key(tx, me.company, made)
    })?;
    keys(tx, me)
}

/// `{"mark"}` of a key of their own.
pub(super) fn end_key(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    let mark = body.str("mark").map_err(|_| bad("mark"))?;
    let mine = field("member_id").eq(me.id);
    let id = own(tx, key::MODEL, &mine, mark)?;
    tx.sudo(|tx| key::end(tx, &[id]))?;
    keys(tx, me)
}

//! Everything that a customer may ask. Their account may read no model, so each answer is read here with `sudo`, after
//! `own` has said that the record is theirs, and has only what is written out here. What is another's, what is hidden and
//! what isn't there all sound the same.

mod approvals;
mod goods;
mod ordering;
mod papers;
mod people;
mod proof;
mod quotes;

use crate::evidence::watch;
use crate::mark;
use crate::member::{self, Me, me};
use app_base::partner;
use mbase::{Dec, Error, Json, Res};
use mkernel::*;

/// How many things one call may ask for.
pub const MOST: usize = 50;
/// Letters of what somebody says.
const LONGEST: usize = 1000;

/// `body` is what came with the call, in this channel. The transaction has to be of the customer, see `member::entrance`.
pub fn answer(tx: &mut Tx, channel: i64, path: &str, body: &Json) -> Res<Json> {
    let me = me(tx, channel)?;
    match path {
        "me" => myself(tx, &me),
        "products" => goods::products(tx, &me, body),
        "prices" => goods::prices(tx, &me, body),
        "addresses" => addresses(tx, &me, body),
        "cart" => ordering::cart(tx, &me, body),
        "cart/one" => ordering::one_cart(tx, &me, body),
        "cart/total" => ordering::total(tx, &me, body),
        "orders/new" => ordering::place(tx, &me, body),
        "orders" => papers::orders(tx, &me, body),
        "orders/one" => papers::one_order(tx, &me, body),
        "orders/again" => ordering::again(tx, &me, body),
        "approvals" => approvals::all(tx, &me, body),
        "approvals/one" => approvals::one(tx, &me, body),
        "approvals/ask" => approvals::ask(tx, &me, body),
        "approvals/accept" => approvals::accept(tx, &me, body),
        "approvals/return" => approvals::send_back(tx, &me, body),
        "approvals/withdraw" => approvals::take_back(tx, &me, body),
        "quotes" => quotes::all(tx, &me, body),
        "quotes/one" => quotes::one(tx, &me, body),
        "quotes/ask" => quotes::ask(tx, &me, body),
        "quotes/accept" => quotes::accept(tx, &me, body),
        "quotes/say" => quotes::say(tx, &me, body),
        "quotes/decline" => quotes::decline(tx, &me, body),
        "people" => people::all(tx, &me),
        "people/save" => people::save(tx, &me, body),
        "people/invite" => people::invite(tx, &me, body),
        "people/rule" => people::rule(tx, &me, body),
        "shipments" => papers::shipments(tx, &me, body),
        "invoices" => papers::invoices(tx, &me, body),
        "shipments/receive" => proof::receive(tx, &me, body),
        "evidence" => proof::of_one_order(tx, &me, body),
        "evidence/one" => proof::one(tx, &me, body),
        "evidence/sign" => proof::agree(tx, &me, body),
        "evidence/file" => proof::bundle(tx, &me, body),
        "keys" => proof::keys(tx, &me),
        "keys/end" => proof::end_key(tx, &me, body),
        _ => Err(missing()),
    }
}

/// A key to sign with. Only for a program that has asked for the password just now: whoever finds an open screen must not be
/// able to sign for its owner from then on.
pub fn new_key(tx: &mut Tx, channel: i64, body: &Json) -> Res<Json> {
    let me = me(tx, channel)?;
    proof::new_key(tx, &me, body)
}

/// The only way from a mark to a record.
fn own(tx: &mut Tx, model: &str, mine: &Domain, mark: &str) -> Res<i64> {
    mark::find(tx, model, mark, mine)?.ok_or_else(missing)
}

fn missing() -> Error {
    Error::NotFound("찾을 수 없습니다.".to_string())
}

fn bad(what: &str) -> Error {
    Error::Invalid(format!("요청의 '{what}'을(를) 읽을 수 없습니다."))
}

fn denied() -> Error {
    Error::Access("이 계정의 역할로는 할 수 없습니다.".to_string())
}

fn words(text: &str) -> Json {
    Json::from(text)
}

fn amount(value: Dec) -> Json {
    Json::from(value.to_string().as_str())
}

fn day(tx: &mut Tx, model: &str, id: i64, name: &str) -> Res<Json> {
    Ok(match tx.date(model, id, name)? {
        Some(date) => Json::from(date.to_string().as_str()),
        None => Json::Null,
    })
}

fn moment(tx: &mut Tx, model: &str, id: i64, name: &str) -> Res<Json> {
    Ok(match tx.datetime(model, id, name)? {
        Some(at) => words(&at.korean_in(tx.zone())),
        None => Json::Null,
    })
}

fn mark_of(tx: &mut Tx, model: &str, id: Option<i64>) -> Res<String> {
    match id {
        Some(id) => mark::of(tx, model, id),
        None => Ok(String::new()),
    }
}

/// Who wants an order, and who says that it shall be one.
struct Spot<'a> {
    asker: &'a Me,
    by: &'a Me,
}

/// What somebody has typed for others to read.
fn said(body: &Json, name: &str) -> Res<String> {
    let text = maybe(body, name)?.unwrap_or("").trim();
    let is_odd = |it: char| it.is_control() && it != '\n';
    if text.chars().count() > LONGEST || text.contains(is_odd) {
        return Err(bad(name));
    }
    Ok(text.to_string())
}

/// A part that may be left out, but not be something else.
fn maybe<'a>(body: &'a Json, name: &str) -> Res<Option<&'a str>> {
    match body.get(name) {
        None | Some(Json::Null) => Ok(None),
        Some(value) => value.as_str().map(Some).ok_or_else(|| bad(name)),
    }
}

/// One page of `mine`, and whether there is more behind it.
fn page(tx: &mut Tx, model: &str, mine: Domain, order: &str, body: &Json) -> Res<(Vec<i64>, bool)> {
    let skip = match body.get("skip") {
        None | Some(Json::Null) => 0,
        Some(value) => value
            .as_int()
            .and_then(|skip| usize::try_from(skip).ok())
            .ok_or_else(|| bad("skip"))?,
    };
    let query = Query::new(mine)
        .order(order)
        .page(skip, MOST.saturating_add(1));
    let mut ids = tx.sudo(|tx| tx.page(model, &query))?;
    let has_more = ids.len() > MOST;
    ids.truncate(MOST);
    Ok((ids, has_more))
}

fn rows(rows: Vec<Json>, has_more: bool) -> Json {
    Json::obj(vec![
        ("rows", Json::Arr(rows)),
        ("more", Json::from(has_more)),
    ])
}

fn myself(tx: &mut Tx, me: &Me) -> Res<Json> {
    let quotes = quotes::are_taken(tx, me)?;
    tx.sudo(|tx| {
        let waiting = approvals::count(tx, me)?;
        let asks = me.buys && tx.text(member::MODEL, me.id, member::ALONE)? != member::ANY;
        let signs = me.buys && me.sees_prices && watch::is_on(tx, me.company)?;
        Ok(Json::obj(vec![
            ("name", words(&tx.text(partner::MODEL, me.partner, "name")?)),
            (
                "company",
                words(&tx.text(partner::MODEL, me.customer, "name")?),
            ),
            ("seller", words(&tx.label("res.company", me.company)?)),
            ("buys", Json::from(me.buys)),
            ("approves", Json::from(me.approves)),
            ("manages", Json::from(me.manages)),
            ("sees_prices", Json::from(me.sees_prices)),
            ("quotes", Json::from(quotes)),
            ("waiting", Json::from(waiting)),
            ("asks", Json::from(asks)),
            ("signs", Json::from(signs)),
        ]))
    })
}

/// Where their goods may go.
fn places(me: &Me) -> Domain {
    field("commercial_id")
        .eq(me.customer)
        .and(field("active").eq(true))
        .and(field("type").is_in(["company", "person", "delivery", "other"]))
}

fn addresses(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    let (ids, has_more) = page(tx, partner::MODEL, places(me), "id", body)?;
    let marks = mark::of_all(tx, partner::MODEL, &ids)?;
    tx.sudo(|tx| {
        let mut found = Vec::new();
        for id in ids {
            found.push(Json::obj(vec![
                ("mark", words(marks.get(&id).map_or("", |it| it.as_str()))),
                ("name", words(&tx.label(partner::MODEL, id)?)),
                ("address", words(&tx.text(partner::MODEL, id, "address")?)),
            ]));
        }
        Ok(rows(found, has_more))
    })
}

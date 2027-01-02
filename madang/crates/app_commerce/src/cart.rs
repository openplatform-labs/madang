//! What a customer is going to order. `version` grows with each change, so that an order can say which one was meant. It is
//! also what waits for a yes at their own company: with goods in it, or with a quotation that somebody wants to accept.

use crate::{channel, member};
use app_base::{partner, product};
use app_crm::{ALL, OWN};
use app_sale::order;
use mbase::{Dec, Error, Res};
use mkernel::*;

pub(crate) const MODEL: &str = "commerce.cart";
pub(crate) const LINE: &str = "commerce.cart.line";
pub(crate) const QUOTE: &str = "quote_id";
/// How many open ones a member may have. A new one pushes out the oldest.
const MOST: usize = 10;
/// Nobody asks for more at a time.
const MOST_ASKED: usize = 50;

pub(crate) const STATE: &str = "state";
pub(crate) const OPEN: &str = "open";
/// Waits for somebody who may say yes. Until then nobody changes it.
pub(crate) const ASKED: &str = "asked";
pub(crate) const RETURNED: &str = "returned";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "장바구니")
        .field(
            "member_id",
            many2one("담은 사람", member::MODEL)
                .required()
                .on_delete_cascade()
                .indexed(),
        )
        .field(
            "channel_id",
            many2one("판매 채널", channel::MODEL)
                .on_delete_cascade()
                .indexed(),
        )
        .field(
            "customer_id",
            many2one("고객사", partner::MODEL).required().indexed(),
        )
        .field(
            "company_id",
            related("파는 회사", "member_id.company_id").stored(),
        )
        .field("version", integer("판").default(1))
        .field(
            "order_id",
            many2one("주문", order::MODEL).on_delete_cascade(),
        )
        .field(
            STATE,
            choice(
                "승인",
                &[
                    (OPEN, "담는 중"),
                    (ASKED, "승인 기다림"),
                    (RETURNED, "돌려보냄"),
                ],
            )
            .required()
            .default(OPEN),
        )
        .field("asked_at", datetime("올린 때"))
        // What they have seen it come to.
        .field("asked_total", decimal("올린 합계"))
        .field("reference", text("고객의 번호"))
        .field(
            "address_id",
            many2one("받는 곳", partner::MODEL).on_delete_set_null(),
        )
        .field("words", multiline("올리면서 한 말"))
        .field(
            "decider_id",
            many2one("정한 사람", member::MODEL).on_delete_set_null(),
        )
        .field("answer", multiline("돌려보내면서 한 말"))
        // Then there is nothing in it: it asks for a yes to this.
        .field(
            QUOTE,
            many2one("수락할 견적", order::MODEL)
                .on_delete_cascade()
                .indexed(),
        )
        .field("line_ids", one2many("담은 것", LINE, "cart_id"))
        .order("id desc")
        .permit(OWN, "r", Domain::All)
        .permit(ALL, "r", Domain::All)
        .restrict("crud", in_my_companies())
        .done()?;
    b.model(LINE, "담은 것")
        .field(
            "cart_id",
            many2one("장바구니", MODEL).required().on_delete_cascade(),
        )
        .field(
            "product_id",
            many2one("상품", product::MODEL)
                .required()
                .on_delete_cascade(),
        )
        .field(
            "company_id",
            related("파는 회사", "cart_id.company_id").stored(),
        )
        .field("quantity", decimal("수량").required())
        .permit(OWN, "r", Domain::All)
        .permit(ALL, "r", Domain::All)
        .restrict("crud", in_my_companies())
        .done()
}

/// What the company of `me` has asked for in this channel, and what became of it.
pub(crate) fn asked(me: &member::Me) -> Domain {
    field("asked_at")
        .is_set()
        .and(field("channel_id").eq(me.channel))
        .and(field("customer_id").eq(me.customer))
        .and(field("company_id").eq(me.company))
}

/// Of these only what waits.
pub(crate) fn waiting(me: &member::Me) -> Domain {
    asked(me)
        .and(field(STATE).eq(ASKED))
        .and(field("order_id").is_empty())
}

/// What goes with it while it waits.
pub(crate) struct Asked<'a> {
    pub total: Dec,
    pub reference: &'a str,
    pub address: Option<i64>,
    pub words: &'a str,
}

pub(crate) fn ask(tx: &mut Tx, me: &member::Me, cart: i64, asked: &Asked) -> Res<()> {
    let own = waiting(me).and(field("member_id").eq(me.id));
    if tx.count(MODEL, own)? >= MOST_ASKED {
        return Err(Error::Conflict(format!(
            "승인을 기다리는 것이 한 사람에 {MOST_ASKED}건까지입니다."
        )));
    }
    // Whoever decides says yes to one version. Asked again, it may go to another place or for another reason.
    let mut version = tx.int(MODEL, cart, "version")?;
    if tx.datetime(MODEL, cart, "asked_at")?.is_some() {
        version = version.saturating_add(1);
    }
    let vals = vals! {
        "version" => version, STATE => ASKED, "asked_at" => tx.now(), "asked_total" => asked.total,
        "reference" => asked.reference, "address_id" => asked.address, "words" => asked.words,
        "decider_id" => Value::Null, "answer" => "",
    };
    tx.write(MODEL, &[cart], vals)
}

/// Asks for a yes to a quotation.
pub(crate) fn ask_for_quote(tx: &mut Tx, me: &member::Me, quote: i64, asked: &Asked) -> Res<i64> {
    if tx.count(MODEL, waiting(me).and(field(QUOTE).eq(quote)))? > 0 {
        return Err(Error::Conflict(
            "이 견적은 이미 승인을 기다립니다.".to_string(),
        ));
    }
    let vals = vals! {
        "member_id" => me.id, "channel_id" => me.channel, "customer_id" => me.customer,
        QUOTE => quote,
    };
    let made = tx.create(MODEL, vals)?;
    ask(tx, me, made, asked)?;
    Ok(made)
}

/// Those of this member in this channel that are no order yet, or also those that are.
pub(crate) fn of(me: &member::Me) -> Domain {
    field("member_id")
        .eq(me.id)
        .and(field("channel_id").eq(me.channel))
        .and(field("customer_id").eq(me.customer))
}

fn lines(goods: &[(i64, Dec)]) -> Vec<Cmd> {
    let line = |(product, quantity): &(i64, Dec)| {
        Cmd::Create(vals! { "product_id" => *product, "quantity" => *quantity })
    };
    goods.iter().map(line).collect()
}

pub(crate) fn make(tx: &mut Tx, me: &member::Me, goods: &[(i64, Dec)]) -> Res<i64> {
    let open = of(me)
        .and(field("order_id").is_empty())
        .and(field(STATE).ne(ASKED))
        .and(field(QUOTE).is_empty());
    let old = tx.search(MODEL, open)?;
    let old: Vec<i64> = old.into_iter().skip(MOST.saturating_sub(1)).collect();
    tx.delete(MODEL, &old)?;
    let vals = vals! {
        "member_id" => me.id, "channel_id" => me.channel, "customer_id" => me.customer,
        "line_ids" => lines(goods),
    };
    tx.create(MODEL, vals)
}

pub(crate) fn fill(tx: &mut Tx, cart: i64, goods: &[(i64, Dec)]) -> Res<()> {
    let old = tx.links(MODEL, cart, "line_ids")?;
    tx.delete(LINE, &old)?;
    let version = tx.int(MODEL, cart, "version")?.saturating_add(1);
    let vals = vals! { "version" => version, "line_ids" => lines(goods), STATE => OPEN };
    tx.write(MODEL, &[cart], vals)
}

pub(crate) fn goods(tx: &mut Tx, cart: i64) -> Res<Vec<(i64, Dec)>> {
    let mut goods = Vec::new();
    for line in tx.links(MODEL, cart, "line_ids")? {
        if let Some(product) = tx.link(LINE, line, "product_id")? {
            goods.push((product, tx.dec(LINE, line, "quantity")?));
        }
    }
    Ok(goods)
}

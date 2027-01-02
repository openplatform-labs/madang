//! What a customer is going to order. `version` grows with each change, so that an order can say which one was meant.

use crate::{channel, member};
use app_base::{partner, product};
use app_crm::{ALL, OWN};
use app_sale::order;
use mbase::{Dec, Res};
use mkernel::*;

pub(crate) const MODEL: &str = "commerce.cart";
pub(crate) const LINE: &str = "commerce.cart.line";
/// How many open ones a member may have. A new one pushes out the oldest.
const MOST: usize = 10;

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
    let open = of(me).and(field("order_id").is_empty());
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
    let vals = vals! { "version" => version, "line_ids" => lines(goods) };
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

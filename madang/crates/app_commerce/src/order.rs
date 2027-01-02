//! In which channel an order came in, and what it was when a customer has sent it.

use crate::member::{self, Me};
use crate::{channel, refuse};
use app_base::partner;
use app_crm::sellers;
use app_sale::{line, order};
use mbase::{Dec, Res};
use mkernel::*;

/// Where it came in. It is written once.
pub const CHANNEL: &str = "channel_id";
/// The same once more, so that another one in `CHANNEL` is noticed. Nobody sees it.
const SEALED: &str = "channel_sealed_id";
/// Who has sent it.
pub const MEMBER: &str = "member_id";
/// Who has said yes to it at their company, if that was somebody else.
pub const APPROVER: &str = "approver_id";
pub const ACCEPTED: &str = "accepted_at";
/// What it came to then.
pub const SUM: &str = "accepted_total";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(order::MODEL)
        .field(
            MEMBER,
            many2one("주문한 고객", member::MODEL).readonly().no_copy(),
        )
        .field(
            APPROVER,
            many2one("승인한 고객", member::MODEL).readonly().no_copy(),
        )
        .field(ACCEPTED, datetime("고객이 보낸 때").readonly().no_copy())
        .field(SUM, decimal("고객이 본 합계").readonly().no_copy())
        .field(
            CHANNEL,
            many2one("판매 채널", channel::MODEL)
                .check_company()
                .on_delete_restrict()
                .readonly()
                .no_copy()
                .indexed(),
        )
        .field(
            SEALED,
            many2one("적힌 채널", channel::MODEL)
                .on_delete_restrict()
                .groups(&[])
                .readonly()
                .no_copy(),
        )
        .on_create(take_in)
        .on_change(&[CHANNEL], keep_channel)
        .done()
}

/// What a customer sends says its channel. Everything else was written down by one of us.
fn take_in(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut own = tx.link(order::MODEL, *id, CHANNEL)?;
        if own.is_none() && tx.link(order::MODEL, *id, MEMBER)?.is_none() {
            let company = tx.link(order::MODEL, *id, "company_id")?;
            own = channel::of_staff(tx, company)?;
            tx.set(order::MODEL, *id, CHANNEL, own)?;
        }
        tx.set(order::MODEL, *id, SEALED, own)?;
    }
    Ok(())
}

/// One from before there were channels may still get one.
fn keep_channel(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.is_new(order::MODEL, *id)? {
            continue;
        }
        let now = tx.link(order::MODEL, *id, CHANNEL)?;
        match tx.link(order::MODEL, *id, SEALED)? {
            None => tx.set(order::MODEL, *id, SEALED, now)?,
            Some(sealed) if now == Some(sealed) => {}
            Some(_) => return Err(refuse("주문의 판매 채널은 바꿀 수 없습니다.")),
        }
    }
    Ok(())
}

/// What goes with the goods.
#[derive(Debug, Clone, Default)]
pub(crate) struct Wish {
    /// The customer's own number for it.
    pub reference: String,
    pub address: Option<i64>,
}

/// The order that these goods would be, and what it comes to.
pub(crate) fn make(tx: &mut Tx, me: &Me, goods: &[(i64, Dec)], wish: &Wish) -> Res<(i64, Dec)> {
    let one = |(product, quantity): &(i64, Dec)| {
        Cmd::Create(vals! { "product_id" => *product, "quantity" => *quantity })
    };
    let mut vals = vals! {
        "partner_id" => me.partner,
        "company_id" => me.company,
        // Without this it would be whoever makes the order, and that is the customer.
        "user_id" => seller(tx, me)?,
        "customer_ref" => &wish.reference,
        MEMBER => me.id,
        CHANNEL => me.channel,
        "warehouse_id" => channel::warehouse(tx, me.channel, me.company)?,
        "line_ids" => goods.iter().map(one).collect::<Vec<Cmd>>(),
    };
    if let Some(list) = channel::prices(tx, me.channel, me.partner)? {
        vals.put("pricelist_id", list);
    }
    if let Some(address) = wish.address {
        vals.put("delivery_partner_id", address);
    }
    let made = tx.create(order::MODEL, vals)?;
    let total = tx.dec(order::MODEL, made, "total")?;
    Ok((made, total))
}

/// A price of nothing is one that somebody has forgotten.
pub(crate) fn has_prices(tx: &mut Tx, id: i64) -> Res<bool> {
    let free = field("order_id")
        .eq(id)
        .and(field("kind").eq("item"))
        .and(field("unit_price").le(Dec::ZERO));
    let total = tx.dec(order::MODEL, id, "total")?;
    Ok(total > Dec::ZERO && tx.count(line::MODEL, free)? == 0)
}

/// Who of us looks after this customer, if it is still somebody who sells.
fn seller(tx: &mut Tx, me: &Me) -> Res<Option<i64>> {
    match tx.link(partner::MODEL, me.customer, "user_id")? {
        Some(user) => tx.find("res.users", sellers().and(field("id").eq(user))),
        None => Ok(None),
    }
}

//! The sales order that a customer has sent, and what it was when they did.

use crate::member::{self, Me};
use app_base::partner;
use app_crm::sellers;
use app_sale::order;
use mbase::{Dec, Res};
use mkernel::*;

/// Who has sent it.
pub const MEMBER: &str = "member_id";
pub const ACCEPTED: &str = "accepted_at";
/// What it came to then.
pub const SUM: &str = "accepted_total";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(order::MODEL)
        .field(
            MEMBER,
            many2one("주문한 고객", member::MODEL).readonly().no_copy(),
        )
        .field(ACCEPTED, datetime("고객이 보낸 때").readonly().no_copy())
        .field(SUM, decimal("고객이 본 합계").readonly().no_copy())
        .done()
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
    let line = |(product, quantity): &(i64, Dec)| {
        Cmd::Create(vals! { "product_id" => *product, "quantity" => *quantity })
    };
    let mut vals = vals! {
        "partner_id" => me.partner,
        "company_id" => me.company,
        // Without this it would be whoever makes the order, and that is the customer.
        "user_id" => seller(tx, me)?,
        "customer_ref" => &wish.reference,
        MEMBER => me.id,
        "line_ids" => goods.iter().map(line).collect::<Vec<Cmd>>(),
    };
    if let Some(address) = wish.address {
        vals.put("delivery_partner_id", address);
    }
    let made = tx.create(order::MODEL, vals)?;
    let total = tx.dec(order::MODEL, made, "total")?;
    Ok((made, total))
}

/// Who of us looks after this customer, if it is still somebody who sells.
fn seller(tx: &mut Tx, me: &Me) -> Res<Option<i64>> {
    match tx.link(partner::MODEL, me.customer, "user_id")? {
        Some(user) => tx.find("res.users", sellers().and(field("id").eq(user))),
        None => Ok(None),
    }
}

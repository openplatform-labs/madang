//! Quotations for a chance.

use crate::{must, one, order};
use app_crm::OWN;
use app_crm::lead::MODEL;
use mbase::Res;
use mkernel::*;
use mui::*;
use std::collections::BTreeMap;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(order::MODEL)
        .field(
            "lead_id",
            many2one("기회", MODEL)
                .check_company()
                .limit_to(field("partner_id").is_set())
                .groups(&[OWN])
                .on_delete_set_null(),
        )
        .done()?;
    b.extend(MODEL)
        .field(
            "order_ids",
            one2many("견적과 주문", order::MODEL, "lead_id").groups(&[OWN]),
        )
        .action(
            Action::new("quote", "견적 만들기", quote)
                .visible_when(field("state").eq("open").and(field("partner_id").is_set())),
        )
        .on_change(&["merged_into_id"], move_orders)
        .done()
}

/// A new quotation with what the chance knows.
fn quote(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let id = one(ids)?;
    let partner = must(tx.link(MODEL, id, "partner_id")?, "거래처")?;
    let company = tx.link(MODEL, id, "company_id")?;
    let vals = vals! {
        "partner_id" => partner,
        "lead_id" => id,
        "company_id" => company,
        "user_id" => tx.link(MODEL, id, "user_id")?,
        "tag_ids" => tx.links(MODEL, id, "tag_ids")?,
    };
    let made = tx.in_company(company, |tx| tx.create(order::MODEL, vals))?;
    Ok(Outcome::open(order::MODEL, made))
}

/// The quotations of a chance go with it into the one that stays.
fn move_orders(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let mut moved: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    for id in ids {
        if let Some(into) = tx.link(MODEL, *id, "merged_into_id")? {
            moved
                .entry(into)
                .or_default()
                .extend(tx.links(MODEL, *id, "order_ids")?);
        }
    }
    for (into, orders) in moved {
        tx.write(order::MODEL, &orders, vals! { "lead_id" => into })?;
    }
    Ok(())
}

pub(crate) fn screens(s: &mut Screens) {
    s.change_form(MODEL, |form| {
        form.next_when(
            "quote",
            field("state").eq("open").and(field("next_date").is_empty()),
        )
        .step(Step::new("quote", "주문", "order_ids").hint("'견적 만들기'를 누르면 이어집니다."))
        .step(order::delivered("order_ids.transfer_ids"))
        .step(order::invoiced("order_ids.item_ids.item_of"))
        .step(order::paid("order_ids.item_ids.item_of"))
    });
    s.change_form(MODEL, |form| {
        form.after("contact").lines(
            Lines::new("order_ids", "견적과 주문")
                .when(field("order_ids").is_set())
                .columns(&["name", "date", "valid_until", "total", "state"])
                .readonly(),
        )
    });
    s.change_form(order::MODEL, |form| form.flow_of("lead_id"));
}

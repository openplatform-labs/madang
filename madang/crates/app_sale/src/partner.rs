//! The orders of a partner, on its form.

use crate::order::screens::{ORDERS, QUOTES};
use crate::{line, one, order};
use app_base::partner::{MODEL, may_buy};
use app_crm::{ALL, OWN};
use mbase::{Dec, Error, Res};
use mkernel::*;
use mui::*;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .field(
            "order_ids",
            one2many("견적과 주문", order::MODEL, "commercial_id").groups(&[OWN]),
        )
        .field(
            "bought",
            money("최근 1년 판매", "book_currency_id")
                .compute(bought, &["parent_id"])
                .reads(&["book_currency_id"])
                .groups(&[ALL])
                .help("지난 열두 달에 확정한 주문의 공급가액입니다."),
        )
        .action(
            Action::new("quote", "견적 만들기", quote)
                .visible_when(
                    field("type")
                        .is_in(["company", "person", "contact"])
                        .and(may_buy()),
                )
                .read_only()
                .groups(&[OWN]),
        )
        .on_delete(keep_used)
        .done()
}

fn bought(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let since = tx.today().add_months(-12)?;
    let company = tx.company();
    let recent = field("state")
        .eq(order::CONFIRMED)
        .and(field("confirmed_on").gt(since))
        .and(field("company_id").eq(company))
        .and(field("partner_id").is_in(ids.to_vec()));
    let groups = tx.group(line::MODEL, recent, &["partner_id"], &["book_untaxed"])?;
    for id in ids {
        let own = groups
            .iter()
            .find(|group| group.keys.first().and_then(|key| key.as_ref_id()) == Some(*id));
        let sum = own.and_then(|group| group.sums.first().copied());
        tx.assign(MODEL, *id, "bought", sum.unwrap_or(Dec::ZERO))?;
    }
    Ok(())
}

fn quote(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let id = one(ids)?;
    let made = tx.create(order::MODEL, vals! { "partner_id" => id })?;
    Ok(Outcome::open(order::MODEL, made))
}

/// `on_delete_restrict` on the order would do the same, but its message says that it is an order, also to those who
/// must not know of it.
fn keep_used(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut used = field("partner_id").eq(*id);
        for name in ["commercial_id", "invoice_partner_id", "delivery_partner_id"] {
            used = used.or(field(name).eq(*id));
        }
        if tx.count(order::MODEL, used)? > 0 {
            let name = tx.label(MODEL, *id)?;
            return Err(Error::Invalid(format!(
                "'{name}'을(를) 쓰는 문서가 있어 삭제할 수 없습니다. 대신 보관하십시오."
            )));
        }
    }
    Ok(())
}

pub(crate) fn screens(s: &mut Screens) {
    s.change_form(MODEL, |form| {
        form.after("lead_ids").lines(
            Lines::new("order_ids", "견적과 주문")
                .columns(&["name", "date", "total", "state"])
                .columns(&["delivery_state", "invoice_state", "user_id"])
                .readonly()
                .when(may_buy())
                .groups(&[OWN])
                .empty("견적과 주문이 없습니다."),
        )
    });
    s.change_form(MODEL, |form| {
        form.change_section("terms", |section| {
            section.item(Item::new("bought").when(may_buy()).groups(&[ALL]))
        })
        .related(Related::new("quotes", "견적", order::MODEL, "commercial_id").list(QUOTES))
        .related(Related::new("orders", "주문", order::MODEL, "commercial_id").list(ORDERS))
    });
}

use super::STAGE;
use crate::order::{self, is_open, waits_for_refund};
use crate::{MANAGER, USER};
use app_base::currency;
use mbase::{Dec, Res};
use mkernel::*;
use mui::place::Place;
use mui::*;

pub(super) fn screens(s: &mut Screens) {
    s.queue(
        Queue::new("purchase.approve", "승인할 발주", order::MODEL)
            .first()
            .groups(&[MANAGER])
            .facets(&["state:to_approve"])
            .sort("date")
            .second("brief")
            .amount("total")
            .action("approve")
            .empty("승인을 기다리는 발주가 없습니다."),
    );
    s.queue(
        Queue::new("purchase.late", "늦은 입고", order::MODEL)
            .groups(&[USER])
            .facets(&["late"])
            .sort("expected")
            .second("brief")
            .due("expected")
            .action("receive")
            .empty("늦은 입고가 없습니다."),
    );
    s.queue(
        Queue::new("purchase.bill", "받을 청구서", order::MODEL)
            .groups(&[USER])
            .facets(&["to_bill"])
            .sort("ordered_date")
            .second("brief")
            .amount("to_bill")
            .action("bill")
            .empty("청구서를 기다리는 발주가 없습니다."),
    );
    s.stat(
        Stat::computed("purchase.month", "이번 달 발주", month)
            .stage(STAGE)
            .groups(&[USER]),
    );
    s.stat(
        Stat::computed("purchase.refund", "받을 환불", refunds)
            .stage(STAGE)
            .groups(&[USER]),
    );
}

/// A refund that the vendor owes is money to ask for, unlike the bills that wait to come. Mostly there is none.
fn refunds(tx: &mut Tx) -> Res<Option<StatValue>> {
    let count = tx.count(order::MODEL, waits_for_refund())?;
    if count == 0 {
        return Ok(None);
    }
    Ok(Some(StatValue {
        text: format!("{count}건"),
        location: Place::list_with(order::MODEL, &["refund".to_string()]).location(),
        note: "돌려보낸 물건".to_string(),
        ..StatValue::default()
    }))
}

/// What was ordered this month, and how much of all orders is still under way.
fn month(tx: &mut Tx) -> Res<Option<StatValue>> {
    let own = field("company_id").eq(tx.company());
    let since = tx.today().month_start();
    let ordered = field("state")
        .eq("confirmed")
        .and(field("ordered_date").ge(since));
    let value = total(tx, own.clone().and(ordered))?;
    let open = tx.count(order::MODEL, own.and(is_open()))?;
    Ok(Some(StatValue {
        amounts: vec![Amount {
            value,
            currency: currency::of_company(tx)?,
        }],
        location: "report/purchase.vendors".to_string(),
        note: format!("진행 중 {open}건"),
        ..StatValue::default()
    }))
}

fn total(tx: &mut Tx, domain: Domain) -> Res<Dec> {
    let found = tx.group(order::MODEL, domain, &[], &["book_untaxed"])?;
    let sum = found.first().and_then(|group| group.sums.first().copied());
    Ok(sum.unwrap_or(Dec::ZERO))
}

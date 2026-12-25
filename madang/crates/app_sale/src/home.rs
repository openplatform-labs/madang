//! What waits for the people who sell, and how the month goes.

use crate::STAGE;
use crate::order::{self, CONFIRMED, ORDERS, QUOTATION, QUOTES};
use app_base::currency;
use app_crm::OWN;
use app_crm::period::month_so_far;
use mbase::Res;
use mkernel::*;
use mui::place::Place;
use mui::*;

pub(crate) fn screens(s: &mut Screens) {
    s.queue(
        Queue::new("sale.waiting", "답을 기다리는 견적", QUOTES)
            .groups(&[OWN])
            .facets(&["answer"])
            .sort("valid_until, id")
            .second("partner_id")
            .owner("user_id")
            .amount("total")
            .due("valid_until")
            .action("confirm")
            .empty("답을 물어볼 견적이 없습니다."),
    );
    s.queue(
        Queue::new("sale.due", "청구할 주문", ORDERS)
            .groups(&[OWN])
            .facets(&["due"])
            .sort("confirmed_on, id")
            .second("partner_id")
            .owner("user_id")
            .amount("to_invoice_total")
            .action("invoice")
            .empty("청구할 것을 모두 청구했습니다."),
    );
    s.stat(
        Stat::computed("sale.month", "이번 달 주문", month)
            .stage(STAGE)
            .groups(&[OWN]),
    );
    s.stat(
        Stat::computed("sale.open", "진행 중인 견적", open)
            .stage(STAGE)
            .groups(&[OWN]),
    );
    s.stat(
        Stat::computed("sale.refund", "돌려줄 환불", refunds)
            .stage(STAGE)
            .groups(&[OWN]),
    );
    let go = |key: &str, label: &str, list: &str, facets: &[&str], detail: &str| {
        let facets: Vec<String> = facets.iter().map(|facet| facet.to_string()).collect();
        Command::go(key, label, &Place::list_with(list, &facets).location())
            .detail(detail)
            .groups(&[OWN])
    };
    s.command(go(
        "sale.mine",
        "내 견적",
        QUOTES,
        &["open", "mine"],
        "내가 맡은 진행 중인 견적",
    ));
    s.command(go(
        "sale.invoice",
        "청구할 주문",
        ORDERS,
        &["due"],
        "송장을 만들 주문",
    ));
    s.command(go(
        "sale.shipping",
        "보낼 주문",
        ORDERS,
        &["shipping"],
        "아직 다 나가지 않은 주문",
    ));
}

/// More was invoiced than was sent. This is no order to invoice. Mostly there is none.
fn refunds(tx: &mut Tx) -> Res<Option<StatValue>> {
    let count = tx.count(order::MODEL, field("invoice_state").eq("refund"))?;
    if count == 0 {
        return Ok(None);
    }
    Ok(Some(StatValue {
        text: format!("{count}건"),
        location: Place::list_with(ORDERS, &["refund".to_string()]).location(),
        note: "보낸 것보다 많이 청구한 주문".to_string(),
        ..StatValue::default()
    }))
}

/// What was ordered this month, in the currency of the books, and in the months before.
fn month(tx: &mut Tx) -> Res<Option<StatValue>> {
    let own = currency::of_company(tx)?;
    let ordered = field("state")
        .eq(CONFIRMED)
        .and(field("company_currency_id").eq(own));
    let found = month_so_far(tx, order::MODEL, ordered, "confirmed_on", "book_untaxed")?;
    let facets = ["month".to_string()];
    Ok(found.map(|month| StatValue {
        amounts: vec![Amount {
            value: month.sum,
            currency: own,
        }],
        note: "세금을 뺀 금액".to_string(),
        trend: month.trend,
        location: Place::list_with(ORDERS, &facets).location(),
        ..StatValue::default()
    }))
}

fn open(tx: &mut Tx) -> Res<Option<StatValue>> {
    let open = field("state").is_in(QUOTATION);
    let groups = tx.group(
        order::MODEL,
        open,
        &["company_currency_id"],
        &["book_untaxed"],
    )?;
    let mut amounts = Vec::new();
    let mut count = 0usize;
    for group in groups {
        let currency = group.keys.first().and_then(|key| key.as_ref_id());
        if let (Some(currency), Some(sum)) = (currency, group.sums.first()) {
            amounts.push(Amount {
                value: *sum,
                currency,
            });
            count = count.saturating_add(group.count);
        }
    }
    if amounts.is_empty() {
        return Ok(None);
    }
    let facets = ["open".to_string()];
    Ok(Some(StatValue {
        amounts,
        note: format!("견적 {count}건"),
        location: Place::list_with(QUOTES, &facets).location(),
        ..StatValue::default()
    }))
}

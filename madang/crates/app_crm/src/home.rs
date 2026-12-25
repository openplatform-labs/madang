//! What a person who sells has to do today, and how the month goes.

use crate::OWN;
use crate::lead::{self, INQUIRIES, OPEN, STEPS, WON};
use crate::period::month_so_far;
use app_base::currency;
use mbase::Res;
use mkernel::*;
use mui::place::Place;
use mui::*;

pub(crate) fn screens(s: &mut Screens) {
    s.queue(
        Queue::new("crm.next", "오늘까지 할 행동", STEPS)
            .groups(&[OWN])
            .facets(&["todo"])
            .sort("next_date, id")
            .second("next_action")
            .amount("expected_revenue")
            .due("next_date")
            .action("finish_step")
            .empty("오늘까지 할 행동을 모두 마쳤습니다."),
    );
    s.queue(
        Queue::new("crm.new", "손대지 않은 문의", INQUIRIES)
            .groups(&[OWN])
            .facets(&["waiting"])
            .sort("date, id")
            .second("company_name")
            .due("date")
            .action("take")
            .action("plan_step")
            .empty("손대지 않은 문의가 없습니다."),
    );
    s.queue(
        Queue::new("crm.stalled", "오래 멈춘 기회", STEPS)
            .groups(&[OWN])
            .facets(&["stalled"])
            .sort("active_on, id")
            .second("commercial_id")
            .owner("user_id")
            .amount("expected_revenue")
            .due("active_on")
            .action("plan_step")
            .empty("멈춘 기회가 없습니다."),
    );
    s.stat(
        Stat::computed("crm.won", "이번 달 수주", won_this_month)
            .stage("crm")
            .groups(&[OWN]),
    );
    s.stat(
        Stat::computed("crm.expected", "진행 중인 예상 매출", expected)
            .stage("crm")
            .groups(&[OWN]),
    );
    let mine = ["state:open", "mine"].map(|facet| facet.to_string());
    let late = ["late"].map(|facet| facet.to_string());
    s.command(
        Command::go(
            "crm.mine",
            "내 기회",
            &Place::list_with(lead::MODEL, &mine).location(),
        )
        .detail("내가 맡은 진행 중인 기회")
        .groups(&[OWN]),
    );
    s.command(
        Command::go(
            "crm.late",
            "늦은 행동",
            &Place::list_with(STEPS, &late).location(),
        )
        .detail("할 날이 지난 다음 행동")
        .groups(&[OWN]),
    );
}

fn won_this_month(tx: &mut Tx) -> Res<Option<StatValue>> {
    let own = currency::of_company(tx)?;
    let won = field("state").eq(WON).and(field("currency_id").eq(own));
    let found = month_so_far(tx, lead::MODEL, won, "closed_on", "expected_revenue")?;
    Ok(found.map(|month| StatValue {
        amounts: vec![Amount {
            value: month.sum,
            currency: own,
        }],
        note: format!("수주 {}건", month.count),
        trend: month.trend,
        location: Place::report("crm.results").location(),
        ..StatValue::default()
    }))
}

fn expected(tx: &mut Tx) -> Res<Option<StatValue>> {
    let open = field("state").eq(OPEN).and(field("partner_id").is_set());
    let sums = ["weighted"];
    let mut amounts = Vec::new();
    let mut count = 0usize;
    for group in tx.group(lead::MODEL, open, &["currency_id"], &sums)? {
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
    Ok(Some(StatValue {
        amounts,
        note: format!("기회 {count}건, 확률 반영"),
        location: Place::report("crm.forecast").location(),
        ..StatValue::default()
    }))
}

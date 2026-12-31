//! What an accountant sees in the morning.

use crate::entry::{LINE, MODEL as MOVE};
use crate::{READER, STAGE, USER, account};
use app_base::currency;
use mbase::{Dec, Res};
use mkernel::*;
use mui::*;

pub(crate) fn screens(s: &mut Screens) {
    s.queue(
        Queue::new("account.overdue", "기한 지난 받을 돈", "account.sale")
            .groups(&[USER])
            .facets(&["overdue"])
            .sort("next_due")
            .second("partner_id")
            .amount("residual")
            .due("next_due")
            .action("pay")
            .empty("기한이 지난 송장이 없습니다."),
    );
    s.queue(
        Queue::new("account.to_pay", "7일 안에 줄 돈", "account.purchase")
            .groups(&[USER])
            .facets(&["soon"])
            .sort("next_due")
            .second("partner_id")
            .amount("residual")
            .due("next_due")
            .action("pay")
            .empty("곧 줄 돈이 없습니다."),
    );
    s.queue(
        Queue::new("account.drafts", "전기할 초안", MOVE)
            .groups(&[USER])
            .facets(&["state:draft"])
            .sort("date")
            .second("kind")
            .amount("total")
            .action("post")
            .empty("전기를 기다리는 초안이 없습니다."),
    );
    let stats = [
        Stat::computed("account.receivable", "받을 돈", receivable),
        Stat::computed("account.payable", "줄 돈", payable),
        Stat::computed("account.cash", "현금과 예금", cash),
        Stat::computed("account.sales", "이번 달 매출", sales),
    ];
    for stat in stats {
        s.stat(stat.stage(STAGE).groups(&[READER]));
    }
}

/// The posted lines of the company on accounts of this type.
fn own(tx: &Tx, kind: &str) -> Domain {
    field("state")
        .eq("posted")
        .and(field("company_id").eq(tx.company()))
        .and(field("account_type").eq(kind))
}

fn sum(tx: &mut Tx, domain: Domain, name: &str) -> Res<Dec> {
    let found = tx.group(LINE, domain, &[], &[name])?;
    let sum = found.first().and_then(|group| group.sums.first().copied());
    Ok(sum.unwrap_or(Dec::ZERO))
}

fn shown(tx: &mut Tx, value: Dec, location: &str) -> Res<StatValue> {
    Ok(StatValue {
        amounts: vec![Amount {
            value,
            currency: currency::of_company(tx)?,
        }],
        location: location.to_string(),
        ..StatValue::default()
    })
}

fn receivable(tx: &mut Tx) -> Res<Option<StatValue>> {
    open(tx, account::RECEIVABLE)
}

fn payable(tx: &mut Tx) -> Res<Option<StatValue>> {
    open(tx, account::PAYABLE)
}

fn open(tx: &mut Tx, kind: &str) -> Res<Option<StatValue>> {
    let is_open = own(tx, kind).and(field("is_open").eq(true));
    let today = tx.today();
    let released = field("due").is_empty().and(field("release_on").lt(today));
    let late = is_open.clone().and(field("due").lt(today).or(released));
    let (mut all, mut overdue) = (sum(tx, is_open, "residual")?, sum(tx, late, "residual")?);
    if kind == account::PAYABLE {
        all = all.neg()?;
        overdue = overdue.neg()?;
    }
    let mut value = shown(tx, all, &format!("report/account.{kind}"))?;
    if overdue.is_positive() && all.is_positive() {
        let part = overdue.mul_div(Dec::from(100), all)?.min(Dec::from(100));
        value.note = format!("{}%가 기한 지남", part.fixed(0));
        value.tone = Tone::Warn;
    }
    Ok(Some(value))
}

fn cash(tx: &mut Tx) -> Res<Option<StatValue>> {
    let own = own(tx, account::CASH);
    let balance = sum(tx, own, "balance")?;
    shown(tx, balance, "list/account.move.line?facets=cash").map(Some)
}

/// Compared with the same days of the month before, since a month that has just begun has little to show.
fn sales(tx: &mut Tx) -> Res<Option<StatValue>> {
    let today = tx.today();
    let own = own(tx, "revenue");
    let within = |since, until| {
        own.clone()
            .and(field("date").ge(since))
            .and(field("date").le(until))
    };
    let now = within(today.month_start(), today);
    let day = today.add_months(-1)?;
    let before = within(day.month_start(), day);
    let now = sum(tx, now, "balance")?.neg()?;
    let before = sum(tx, before, "balance")?.neg()?;
    let mut value = shown(tx, now, "report/account.income")?;
    if before.is_positive() {
        let change = now.sub(before)?.mul_div(Dec::from(100), before)?;
        let sign = if change.is_negative() { "" } else { "+" };
        value.note = format!("지난달 같은 날까지보다 {sign}{}%", change.fixed(0));
    }
    Ok(Some(value))
}

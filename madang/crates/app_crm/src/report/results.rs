//! What was won and what was lost.

use super::{Sums, count, ended, name_of, opens, percent, since, until};
use crate::lead;
use crate::lead::{LOST, WON};
use mbase::Res;
use mkernel::*;
use mui::*;

pub(super) fn view() -> ReportView {
    let ways = [
        ("closed_on:month", "끝난 월"),
        ("user_id", "담당자"),
        ("team_id", "영업팀"),
        ("commercial_id", "거래처"),
    ];
    ReportView::new("crm.results", "수주와 실주", results)
        .note("수주율은 끝난 기회 가운데 수주한 것의 비율입니다.")
        .param(
            Param::choice("by", "나누는 기준", &ways)
                .required()
                .default("closed_on:month"),
        )
        .param(since())
        .param(until())
}

/// How the chances of one row ended.
#[derive(Debug, Default)]
struct Ended {
    won: usize,
    lost: usize,
    amount: Sums,
}

fn results(tx: &mut Tx, params: &Vals) -> Res<Report> {
    let chances = ended(params, &[WON, LOST])?.and(field("partner_id").is_set());
    let mut report = Report::new(vec![
        ReportColumn::text("구분"),
        ReportColumn::number("수주").digits(0),
        ReportColumn::money("수주 금액"),
        ReportColumn::number("실주").digits(0),
        ReportColumn::number("수주율(%)").digits(1),
    ]);
    let mut all = Ended::default();
    for group in tx.group(lead::MODEL, chances, &[&params.text("by")], &[])? {
        let mut row = Ended::default();
        read(tx, &group.domain, &mut row)?;
        read(tx, &group.domain, &mut all)?;
        let name = name_of(&group);
        let title = format!("끝난 기회: {name}");
        let line = ReportRow::new(cells(name, row)?);
        report.row(line.opens(opens(group.domain, &title)));
    }
    if !report.rows.is_empty() {
        report.totals = cells("합계".to_string(), all)?;
        report.chart = Some(ReportChart {
            kind: ChartKind::Bar,
            title: "수주와 실주 건수".to_string(),
            names: 0,
            values: vec![1, 3],
        });
    }
    Ok(report)
}

fn read(tx: &mut Tx, chances: &Domain, ended: &mut Ended) -> Res<()> {
    let by = ["state", "currency_id"];
    for group in tx.group(lead::MODEL, chances.clone(), &by, &["expected_revenue"])? {
        if group.keys.first() == Some(&Value::from(WON)) {
            ended.won = ended.won.saturating_add(group.count);
            let currency = group.keys.get(1).and_then(|key| key.as_ref_id());
            for sum in &group.sums {
                ended.amount.add(*sum, currency)?;
            }
        } else {
            ended.lost = ended.lost.saturating_add(group.count);
        }
    }
    Ok(())
}

fn cells(name: String, ended: Ended) -> Res<Vec<ReportCell>> {
    Ok(vec![
        ReportCell::Text(name),
        count(ended.won)?,
        ended.amount.cell(),
        count(ended.lost)?,
        percent(ended.won, ended.won.saturating_add(ended.lost))?,
    ])
}

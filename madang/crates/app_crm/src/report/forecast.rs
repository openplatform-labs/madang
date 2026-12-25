//! What the open chances may bring.

use super::{Sums, count, name_of, opens};
use crate::lead;
use mbase::Res;
use mkernel::*;
use mui::*;

pub(super) fn view() -> ReportView {
    let ways = [
        ("close_date:month", "수주 예정 월"),
        ("stage_id", "단계"),
        ("user_id", "담당자"),
        ("team_id", "영업팀"),
    ];
    ReportView::new("crm.forecast", "영업 전망", forecast)
        .note("진행 중인 기회입니다. 확률 반영 매출은 예상 매출에 성공 확률을 곱한 것입니다.")
        .param(
            Param::choice("by", "나누는 기준", &ways)
                .required()
                .default("close_date:month"),
        )
}

fn forecast(tx: &mut Tx, params: &Vals) -> Res<Report> {
    let open = field("state").eq("open").and(field("partner_id").is_set());
    let by = params.text("by");
    let mut report = Report::new(vec![
        ReportColumn::text("구분"),
        ReportColumn::number("건수").digits(0),
        ReportColumn::money("예상 매출"),
        ReportColumn::money("확률 반영 매출"),
    ]);
    let sums = ["expected_revenue", "weighted"];
    let (mut all, mut revenue, mut weighted) = (0usize, Sums::default(), Sums::default());
    for group in tx.group(lead::MODEL, open, &[&by, "currency_id"], &sums)? {
        let currency = group.keys.get(1).and_then(|key| key.as_ref_id());
        let (Some(currency), [whole, likely]) = (currency, group.sums.as_slice()) else {
            continue;
        };
        let name = name_of(&group);
        let row = ReportRow::new(vec![
            ReportCell::Text(name.clone()),
            count(group.count)?,
            ReportCell::Money(*whole, currency),
            ReportCell::Money(*likely, currency),
        ]);
        all = all.saturating_add(group.count);
        revenue.add(*whole, Some(currency))?;
        weighted.add(*likely, Some(currency))?;
        report.row(row.opens(opens(group.domain, &format!("진행 중: {name}"))));
    }
    if all > 0 {
        report.totals = vec![
            ReportCell::Text("합계".to_string()),
            count(all)?,
            revenue.cell(),
            weighted.cell(),
        ];
        report.chart = Some(ReportChart {
            kind: ChartKind::Bar,
            title: "예상 매출".to_string(),
            names: 0,
            values: vec![2, 3],
        });
    }
    Ok(report)
}

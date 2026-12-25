//! Why chances were lost.

use super::{Sums, count, ended, name_of, opens, percent, since, until};
use crate::lead;
use crate::lead::LOST;
use mbase::Res;
use mkernel::*;
use mui::*;

pub(super) fn view() -> ReportView {
    ReportView::new("crm.reasons", "실주 사유", reasons)
        .note("기간 안에 실주로 닫은 기회를 사유별로 모았습니다.")
        .param(since())
        .param(until())
}

fn reasons(tx: &mut Tx, params: &Vals) -> Res<Report> {
    let lost = ended(params, &[LOST])?.and(field("partner_id").is_set());
    let all = tx.count(lead::MODEL, lost.clone())?;
    let mut report = Report::new(vec![
        ReportColumn::text("사유"),
        ReportColumn::number("건수").digits(0),
        ReportColumn::number("비율(%)").digits(1),
        ReportColumn::money("놓친 매출"),
    ]);
    let mut whole = Sums::default();
    for group in tx.group(lead::MODEL, lost, &["lost_reason_id"], &[])? {
        let mut missed = Sums::default();
        let by = ["currency_id"];
        for part in tx.group(
            lead::MODEL,
            group.domain.clone(),
            &by,
            &["expected_revenue"],
        )? {
            let currency = part.keys.first().and_then(|key| key.as_ref_id());
            for sum in &part.sums {
                missed.add(*sum, currency)?;
                whole.add(*sum, currency)?;
            }
        }
        let name = name_of(&group);
        let title = format!("실주: {name}");
        let row = ReportRow::new(vec![
            ReportCell::Text(name),
            count(group.count)?,
            percent(group.count, all)?,
            missed.cell(),
        ]);
        report.row(row.opens(opens(group.domain, &title)));
    }
    if all > 0 {
        report.totals = vec![
            ReportCell::Text("합계".to_string()),
            count(all)?,
            ReportCell::Blank,
            whole.cell(),
        ];
        report.chart = Some(ReportChart {
            kind: ChartKind::Donut,
            title: "실주 사유".to_string(),
            names: 0,
            values: vec![1],
        });
    }
    Ok(report)
}

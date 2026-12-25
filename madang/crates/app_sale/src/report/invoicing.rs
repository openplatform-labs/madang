//! How much of the orders is invoiced, and what still has to be.

use super::*;
use crate::order;

pub(super) fn view() -> ReportView {
    let ways = [
        ("commercial_id", "고객"),
        ("user_id", "담당자"),
        ("team_id", "영업팀"),
        ("confirmed_on:month", "월"),
    ];
    ReportView::new("sale.invoicing", "주문과 청구", invoicing)
        .note("세금을 포함한 금액입니다. '청구함'에는 초안 송장도 들어 있고 환불은 뺐습니다.")
        .param(
            Param::choice("by", "나누는 기준", &ways)
                .required()
                .default("commercial_id"),
        )
        .param(since())
        .param(until())
}

const FIGURES: [&str; 4] = [
    "total",
    "invoiced_total",
    "to_invoice_total",
    "deposit_open",
];

/// The orders of a row, and one sum for each figure and currency. Different currencies are never added up.
#[derive(Debug, Default)]
struct Row {
    orders: usize,
    sums: [Vec<Amount>; 4],
}

impl Row {
    fn read(tx: &mut Tx, orders: &Domain) -> Res<Row> {
        let mut row = Row::default();
        for group in tx.group(order::MODEL, orders.clone(), &["currency_id"], &FIGURES)? {
            row.orders = row.orders.saturating_add(group.count);
            let currency = group.keys.first().and_then(|key| key.as_ref_id());
            let Some(currency) = currency else {
                continue;
            };
            for (sums, value) in row.sums.iter_mut().zip(&group.sums) {
                sums.push(Amount {
                    value: *value,
                    currency,
                });
            }
        }
        Ok(row)
    }

    fn cells(self, name: String) -> Res<Vec<ReportCell>> {
        let mut cells = vec![ReportCell::Text(name), count(self.orders)?];
        for mut sums in self.sums {
            sums.retain(|sum| !sum.value.is_zero());
            cells.push(if sums.is_empty() {
                ReportCell::Blank
            } else {
                ReportCell::Amounts(sums)
            });
        }
        Ok(cells)
    }
}

fn invoicing(tx: &mut Tx, params: &Vals) -> Res<Report> {
    let orders = in_days(params)?.and(field("state").eq(order::CONFIRMED));
    let mut report = Report::new(vec![
        ReportColumn::text("구분"),
        ReportColumn::number("주문").digits(0),
        ReportColumn::money("주문 금액"),
        ReportColumn::money("청구함"),
        ReportColumn::money("지금 청구할 것"),
        ReportColumn::money("남은 선급금"),
    ]);
    let groups = tx.group(order::MODEL, orders.clone(), &[&params.text("by")], &[])?;
    let hidden = groups.len().saturating_sub(MOST);
    for group in groups.into_iter().take(MOST) {
        let name = name_of(&group);
        let title = format!("주문: {name}");
        let cells = Row::read(tx, &group.domain)?.cells(name)?;
        report.row(ReportRow::new(cells).opens(opens(order::MODEL, group.domain, &title)));
    }
    if !report.rows.is_empty() {
        report.totals = Row::read(tx, &orders)?.cells("합계".to_string())?;
    }
    if hidden > 0 {
        report.note = format!("줄이 많아 뒤의 {hidden}개는 보이지 않습니다. 기간을 줄이십시오.");
    }
    Ok(report)
}

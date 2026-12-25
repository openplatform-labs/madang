//! What was ordered, without taxes, and what is left of it after the cost of the goods.

use super::*;
use crate::{line, order};
use app_base::currency;
use app_crm::MANAGER;

const BY_MONTH: &str = "confirmed_on:month";

pub(super) fn view() -> ReportView {
    let ways = [
        (BY_MONTH, "월"),
        ("partner_id", "고객"),
        ("product_id", "상품"),
        ("category_id", "상품 분류"),
        ("user_id", "담당자"),
        ("team_id", "영업팀"),
    ];
    ReportView::new("sale.sales", "판매 분석", sales)
        .note("확정한 주문의 금액입니다. 세금은 뺐고, 외화는 견적일의 환율로 바꾸었습니다.")
        .param(
            Param::choice("by", "나누는 기준", &ways)
                .required()
                .default(BY_MONTH),
        )
        .param(since())
        .param(until())
}

struct Row {
    name: String,
    orders: usize,
    amount: Dec,
    /// Only for those who may know it.
    margin: Option<Dec>,
    behind: Domain,
}

fn sales(tx: &mut Tx, params: &Vals) -> Res<Report> {
    let by = params.text("by");
    let has_margin = tx.has_group(MANAGER)?;
    let sums: &[&str] = if has_margin {
        &["book_untaxed", "book_margin"]
    } else {
        &["book_untaxed"]
    };
    let sold = in_days(params)?
        .and(field("state").eq(order::CONFIRMED))
        .and(field("kind").eq(line::ITEM))
        .and(field("company_id").eq(tx.company()));
    let mut rows = Vec::new();
    for group in tx.group(line::MODEL, sold.clone(), &[&by], sums)? {
        let orders = tx.group(line::MODEL, group.domain.clone(), &["order_id"], &[])?;
        rows.push(Row {
            name: name_of(&group),
            orders: orders.len(),
            amount: group.sums.first().copied().unwrap_or(Dec::ZERO),
            margin: group.sums.get(1).copied(),
            behind: group.domain,
        });
    }
    if by != BY_MONTH {
        rows.sort_by(|one, other| (other.amount, &one.name).cmp(&(one.amount, &other.name)));
    }
    let orders = tx.group(line::MODEL, sold.clone(), &["order_id"], &[])?;
    let all = Row {
        name: "합계".to_string(),
        orders: orders.len(),
        amount: sum(rows.iter().map(|row| row.amount))?,
        margin: match has_margin {
            true => Some(sum(rows.iter().filter_map(|row| row.margin))?),
            false => None,
        },
        behind: sold,
    };

    let mut columns = vec![
        ReportColumn::text("구분"),
        ReportColumn::number("주문").digits(0),
        ReportColumn::money("판매 금액"),
        ReportColumn::number("비중(%)").digits(1),
    ];
    if has_margin {
        columns.push(ReportColumn::money("이익"));
        columns.push(ReportColumn::number("이익률(%)").digits(1));
    }
    let own = currency::of_company(tx)?;
    let mut report = Report::new(columns);
    let hidden = rows.len().saturating_sub(MOST);
    for row in rows.into_iter().take(MOST) {
        let title = format!("판매: {}", row.name);
        let cells = cells(&row, all.amount, own)?;
        report.row(ReportRow::new(cells).opens(opens(line::MODEL, row.behind, &title)));
    }
    if !report.rows.is_empty() {
        report.totals = cells(&all, all.amount, own)?;
        report.chart = Some(ReportChart {
            kind: ChartKind::Bar,
            title: "판매 금액".to_string(),
            names: 0,
            values: vec![2],
        });
    }
    if hidden > 0 {
        report.note = format!("줄이 많아 뒤의 {hidden}개는 보이지 않습니다. 기간을 줄이십시오.");
    }
    Ok(report)
}

fn sum<I: Iterator<Item = Dec>>(amounts: I) -> Res<Dec> {
    let mut sum = Dec::ZERO;
    for amount in amounts {
        sum = sum.add(amount)?;
    }
    Ok(sum)
}

fn cells(row: &Row, all: Dec, currency: i64) -> Res<Vec<ReportCell>> {
    let mut cells = vec![
        ReportCell::Text(row.name.clone()),
        count(row.orders)?,
        ReportCell::Money(row.amount, currency),
        percent(row.amount, all)?,
    ];
    if let Some(margin) = row.margin {
        cells.push(ReportCell::Money(margin, currency));
        cells.push(percent(margin, row.amount)?);
    }
    Ok(cells)
}

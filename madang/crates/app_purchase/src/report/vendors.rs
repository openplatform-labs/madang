use super::*;
use app_base::{currency, partner};
use app_stock::transfer;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn screens(s: &mut Screens) {
    s.report(
        view("purchase.vendors", "공급처별 구매", run)
            .note("납기 준수는 예정일까지 다 온 입고의 비율입니다."),
    );
}

#[derive(Default)]
struct Row {
    amount: Dec,
    orders: BTreeSet<i64>,
    /// Receipts that came, and those of them that came in time.
    came: i64,
    in_time: i64,
}

fn run(tx: &mut Tx, params: &Vals) -> Res<Report> {
    let own = ordered(tx, params)?;
    let mut rows: BTreeMap<i64, Row> = BTreeMap::new();
    let by = ["partner_id", "order_id"];
    for group in tx.group(line::MODEL, own.clone(), &by, &["book_untaxed"])? {
        let mut keys = group.keys.iter().map(|key| key.as_ref_id());
        let (Some(Some(partner)), Some(Some(order))) = (keys.next(), keys.next()) else {
            continue;
        };
        let row = rows.entry(partner).or_default();
        row.amount = row
            .amount
            .add(group.sums.first().copied().unwrap_or(Dec::ZERO))?;
        row.orders.insert(order);
    }
    for row in rows.values_mut() {
        punctual(tx, row)?;
    }
    let currency = currency::of_company(tx)?;
    let mut total = Dec::ZERO;
    let mut named = Vec::new();
    for (partner, row) in rows {
        total = total.add(row.amount)?;
        named.push((
            row.amount.neg()?,
            tx.label(partner::MODEL, partner)?,
            partner,
            row,
        ));
    }
    named.sort_by(|one, other| (one.0, &one.1).cmp(&(other.0, &other.1)));
    let mut report = Report::new(vec![
        ReportColumn::text("공급처"),
        ReportColumn::money("구매 금액"),
        ReportColumn::number("비중(%)").digits(1),
        ReportColumn::number("발주"),
        ReportColumn::number("납기 준수(%)").digits(1),
    ]);
    let mut orders = 0usize;
    let (mut came, mut in_time) = (0i64, 0i64);
    for (place, (_, name, partner, row)) in named.iter().enumerate() {
        orders = orders.saturating_add(row.orders.len());
        came = came.saturating_add(row.came);
        in_time = in_time.saturating_add(row.in_time);
        if place < MOST {
            let cells = vec![
                text(name),
                ReportCell::Money(row.amount, currency),
                percent(row.amount, total)?,
                text(&row.orders.len().to_string()),
                percent(Dec::from_int(row.in_time)?, Dec::from_int(row.came)?)?,
            ];
            let own = own.clone().and(field("partner_id").eq(*partner));
            report.row(ReportRow::new(cells).opens(items(own, name)));
        }
    }
    report.totals = vec![
        text("합계"),
        ReportCell::Money(total, currency),
        ReportCell::Blank,
        text(&orders.to_string()),
        percent(Dec::from_int(in_time)?, Dec::from_int(came)?)?,
    ];
    if named.len() > MOST {
        report.note = cut_note(named.len());
    }
    if named.len() > 1 {
        report.chart = Some(ReportChart {
            kind: ChartKind::Bar,
            title: "공급처별 금액".to_string(),
            names: 0,
            values: vec![1],
        });
    }
    Ok(report)
}

/// Counts the receipts of the orders that came, also those that came after the day on which they were expected.
fn punctual(tx: &mut Tx, row: &mut Row) -> Res<()> {
    let orders: Vec<i64> = row.orders.iter().copied().collect();
    let came = field("purchase_id")
        .is_in(orders)
        .and(field("return_of_id").is_empty())
        .and(field("state").eq("done"));
    tx.sudo(|tx| {
        for id in tx.search(transfer::MODEL, came)? {
            row.came = row.came.saturating_add(1);
            let planned = tx.date(transfer::MODEL, id, "date")?;
            if tx.date(transfer::MODEL, id, "done_date")? <= planned {
                row.in_time = row.in_time.saturating_add(1);
            }
        }
        Ok(())
    })
}

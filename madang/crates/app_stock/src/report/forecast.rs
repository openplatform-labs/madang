//! What is there and how it will develop as transfers come and go: for one product by date, or an overview of all.

use super::quantity;
use crate::levels::{self, Levels};
use crate::{USER, moves, quant, state, transfer, warehouse};
use app_base::product;
use mbase::{Dec, Res};
use mkernel::*;
use mui::*;
use std::collections::BTreeSet;

pub(super) fn screens(s: &mut Screens) {
    s.report(
        ReportView::new("stock.forecast", "예상 재고", run)
            .stage("stock")
            .groups(&[USER])
            .note("상품을 고르면 예정일 순서로 남을 수량을 보입니다.")
            .param(
                Param::record("product", "상품", product::MODEL)
                    .placeholder("모든 상품")
                    .limit_to(field("is_stocked").eq(true)),
            )
            .param(Param::record("warehouse", "창고", warehouse::MODEL).placeholder("모든 창고")),
    );
}

fn run(tx: &mut Tx, params: &Vals) -> Res<Report> {
    let warehouse = params.value("warehouse").as_ref_id();
    match params.value("product").as_ref_id() {
        Some(product) => by_date(tx, product, warehouse),
        None => overview(tx, warehouse),
    }
}

/// Products that are there or on their way.
fn overview(tx: &mut Tx, warehouse: Option<i64>) -> Res<Report> {
    let mut products = BTreeSet::new();
    let open = field("state")
        .is_in(state::OPEN)
        .and(field("product_id.is_stocked").eq(true));
    for (model, domain) in [(quant::MODEL, Domain::All), (moves::MODEL, open)] {
        for group in tx.group(model, domain, &["product_id"], &[])? {
            products.extend(group.keys.first().and_then(|key| key.as_ref_id()));
        }
    }
    let ids: Vec<i64> = products.into_iter().collect();
    let all = levels::of_all(tx, &ids, warehouse)?;
    let mut report = Report::new(vec![
        ReportColumn::text("상품"),
        ReportColumn::number("보유"),
        ReportColumn::number("예약"),
        ReportColumn::number("가용"),
        ReportColumn::number("입고 예정"),
        ReportColumn::number("출고 예정"),
        ReportColumn::number("예상 재고"),
    ]);
    for product in tx.search(product::MODEL, field("id").is_in(ids))? {
        let levels = all.get(&product).copied().unwrap_or_default();
        if levels == Levels::default() {
            continue;
        }
        let forecast = levels.forecast()?;
        let row = ReportRow::new(vec![
            ReportCell::Text(tx.label(product::MODEL, product)?),
            quantity(levels.on_hand),
            some(levels.reserved),
            quantity(levels.free),
            some(levels.coming),
            some(levels.going),
            quantity(forecast),
        ]);
        let row = row.opens(Outcome::open(product::MODEL, product));
        report.row(if forecast.is_negative() {
            row.tone(Tone::Bad)
        } else {
            row
        });
    }
    Ok(report)
}

/// In a long list, zeros hide what is on its way.
fn some(value: Dec) -> ReportCell {
    if value.is_zero() {
        ReportCell::Blank
    } else {
        quantity(value)
    }
}

fn by_date(tx: &mut Tx, product: i64, warehouse: Option<i64>) -> Res<Report> {
    let mut left = levels::of(tx, product, warehouse)?.on_hand;
    let mut report = Report::new(vec![
        ReportColumn::date("예정일"),
        ReportColumn::text("입출고"),
        ReportColumn::text("거래처"),
        ReportColumn::number("들어옴"),
        ReportColumn::number("나감"),
        ReportColumn::number("남음"),
    ]);
    report.row(ReportRow::new(vec![
        ReportCell::Date(tx.today()),
        ReportCell::Text("지금 있는 것".to_string()),
        ReportCell::Blank,
        ReportCell::Blank,
        ReportCell::Blank,
        quantity(left),
    ]));
    let open = field("product_id")
        .eq(product)
        .and(field("state").is_in(state::OPEN));
    for id in tx.page(moves::MODEL, &Query::new(open).order("date, id"))? {
        let from_here = is_here(tx, id, "source_id", warehouse)?;
        let to_here = is_here(tx, id, "target_id", warehouse)?;
        if from_here == to_here {
            continue;
        }
        let needed = tx.dec(moves::MODEL, id, "needed")?;
        let (came, went) = if to_here {
            left = left.add(needed)?;
            (quantity(needed), ReportCell::Blank)
        } else {
            left = left.sub(needed)?;
            (ReportCell::Blank, quantity(needed))
        };
        let row = ReportRow::new(vec![
            match tx.date(moves::MODEL, id, "date")? {
                Some(date) => ReportCell::Date(date),
                None => ReportCell::Blank,
            },
            ReportCell::Text(tx.link_label(moves::MODEL, id, "transfer_id")?),
            ReportCell::Text(tx.link_label(moves::MODEL, id, "partner_id")?),
            came,
            went,
            quantity(left),
        ]);
        let row = if left < Dec::ZERO {
            row.tone(Tone::Bad)
        } else {
            row
        };
        report.row(match tx.link(moves::MODEL, id, "transfer_id")? {
            Some(transfer) => row.opens(Outcome::open(transfer::MODEL, transfer)),
            None => row,
        });
    }
    Ok(report)
}

/// Whether one end of a line lies in the warehouse, or in any warehouse of the company.
fn is_here(tx: &mut Tx, id: i64, end: &str, warehouse: Option<i64>) -> Res<bool> {
    if tx.text(moves::MODEL, id, &format!("{end}.kind"))? != "internal" {
        return Ok(false);
    }
    let own = tx.link(moves::MODEL, id, &format!("{end}.warehouse_id"))?;
    Ok(match warehouse {
        Some(_) => own == warehouse,
        None => tx.link(moves::MODEL, id, &format!("{end}.company_id"))? == tx.company(),
    })
}

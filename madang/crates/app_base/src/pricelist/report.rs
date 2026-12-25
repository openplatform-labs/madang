//! Tries a price list out: what would this product cost, and why?

use super::price::{Want, currency_of, price};
use super::{MODEL, RULES};
use crate::rail::PRICES;
use crate::{product, unit};
use mbase::{Dec, Res};
use mkernel::*;
use mui::{Param, Report, ReportCell, ReportColumn, ReportRow, ReportView, Screens};

pub(super) fn screens(s: &mut Screens) {
    s.report(
        ReportView::new("base.price_check", "가격 확인", check)
            .stage(PRICES)
            .note("상품을 고르면 가격표마다 얼마인지, 어느 규칙 때문인지 보여 줍니다.")
            .param(Param::record("product", "상품", product::MODEL).required())
            .param(Param::number("quantity", "수량", 6).default(1))
            .param(Param::record("unit", "단위", unit::MODEL).placeholder("상품 단위"))
            .param(Param::date("date", "날짜").default_with(this_day))
            .param(Param::record("list", "가격표", MODEL).placeholder("모든 가격표")),
    );
}

fn this_day(tx: &mut Tx) -> Res<Input> {
    Ok(Input::from(tx.today()))
}

/// One row for each list, so that a wrong rule stands out.
fn check(tx: &mut Tx, params: &Vals) -> Res<Report> {
    let mut report = Report::new(vec![
        ReportColumn::text("가격표"),
        ReportColumn::money("단가"),
        ReportColumn::money("금액"),
        ReportColumn::text("적용한 규칙"),
        ReportColumn::text("방식"),
        ReportColumn::money("견적서의 단가"),
        ReportColumn::number("견적서의 할인(%)").hide_narrow(),
    ]);
    let Value::Ref(product) = params.value("product") else {
        return Ok(report);
    };
    let unit = match params.value("unit") {
        Value::Ref(unit) => Some(unit),
        _ => tx.link(product::MODEL, product, "unit_id")?,
    };
    let Some(unit) = unit else {
        return Ok(report);
    };
    let date = match params.value("date") {
        Value::Date(date) => date,
        _ => tx.today(),
    };
    let want = Want {
        product,
        quantity: params.dec("quantity").unwrap_or(Dec::ONE),
        unit,
        date,
        options: Vec::new(),
    };
    let lists = match params.value("list") {
        Value::Ref(list) => vec![list],
        _ => tx.search(MODEL, Domain::All)?,
    };
    for list in lists {
        let row = row(tx, list, &want)?;
        report.row(row);
    }
    Ok(report)
}

fn row(tx: &mut Tx, list: i64, want: &Want) -> Res<ReportRow> {
    let found = price(tx, Some(list), want)?;
    let (rule, summary) = match found.rule {
        Some(rule) if tx.may_record(RULES, rule, Access::Read)? => (
            tx.text(RULES, rule, "target")?,
            tx.text(RULES, rule, "summary")?,
        ),
        // With the percentage the price would tell the cost.
        Some(rule) => (
            tx.sudo(|tx| tx.text(RULES, rule, "target"))?,
            "원가 기준".to_string(),
        ),
        None => ("규칙 없음".to_string(), "판매가".to_string()),
    };
    let currency = currency_of(tx, Some(list))?;
    let amount = found.price.mul(want.quantity)?;
    let cells = vec![
        ReportCell::Text(tx.label(MODEL, list)?),
        ReportCell::Money(found.price, currency),
        ReportCell::Money(amount, currency),
        ReportCell::Text(rule),
        ReportCell::Text(summary),
        ReportCell::Money(found.full_price, currency),
        ReportCell::Number(found.discount),
    ];
    Ok(ReportRow::new(cells).opens(Outcome::open(MODEL, list)))
}

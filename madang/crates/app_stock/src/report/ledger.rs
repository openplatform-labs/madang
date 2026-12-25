//! For each product, what was there at the start of a period, what came and went, and what was left.

use super::quantity;
use crate::{MANAGER, value};
use app_base::{currency, product};
use mbase::{Date, Dec, Res};
use mkernel::*;
use mui::*;
use std::collections::BTreeMap;

pub(super) fn screens(s: &mut Screens) {
    s.report(
        ReportView::new("stock.ledger", "재고수불부", run)
            .stage("stock")
            .groups(&[MANAGER])
            .note("금액은 이동평균 원가입니다. 위치만 옮긴 것은 나오지 않습니다.")
            .param(Param::date("since", "시작일").default_with(month_start))
            .param(Param::date("until", "종료일").default_with(until_today))
            .param(Param::record("category", "분류", product::CATEGORY).placeholder("모든 분류")),
    );
}

fn month_start(tx: &mut Tx) -> Res<Input> {
    Ok(Input::from(tx.today().month_start()))
}

fn until_today(tx: &mut Tx) -> Res<Input> {
    Ok(Input::from(tx.today()))
}

/// Quantity and amount.
#[derive(Clone, Copy, Default)]
struct Pair(Dec, Dec);

impl Pair {
    fn add(&self, other: Pair) -> Res<Pair> {
        Ok(Pair(self.0.add(other.0)?, self.1.add(other.1)?))
    }

    fn neg(&self) -> Res<Pair> {
        Ok(Pair(self.0.neg()?, self.1.neg()?))
    }
}

#[derive(Default)]
struct Line {
    name: String,
    opening: Pair,
    came: Pair,
    went: Pair,
    /// Changes of the cost alone.
    revalued: Dec,
}

impl Line {
    fn closing(&self) -> Res<Pair> {
        let moved = self.opening.add(self.came)?.add(self.went.neg()?)?;
        Ok(Pair(moved.0, moved.1.add(self.revalued)?))
    }
}

fn run(tx: &mut Tx, params: &Vals) -> Res<Report> {
    let today = tx.today();
    let since = day(params, "since").unwrap_or(today.month_start());
    let until = day(params, "until").unwrap_or(today);
    let mut own = field("company_id").eq(tx.company());
    if let Some(category) = params.value("category").as_ref_id() {
        own = own.and(field("category_id").child_of(category));
    }
    let lines = lines(tx, &own, since, until)?;
    let currency = currency::of_company(tx)?;
    let mut report = Report::new(vec![
        ReportColumn::text("상품"),
        ReportColumn::number("기초"),
        ReportColumn::money("기초 금액"),
        ReportColumn::number("입고"),
        ReportColumn::money("입고 금액"),
        ReportColumn::number("출고"),
        ReportColumn::money("출고 금액"),
        ReportColumn::money("원가 조정"),
        ReportColumn::number("기말"),
        ReportColumn::money("기말 금액"),
    ]);
    let period = own
        .and(field("date").ge(since))
        .and(field("date").le(until));
    let mut all = Line::default();
    for (product, line) in &lines {
        let opens = Outcome::OpenList {
            model: value::MODEL.to_string(),
            domain: period.clone().and(field("product_id").eq(*product)),
            title: line.name.clone(),
        };
        report.row(ReportRow::new(cells(line, currency, true)?).opens(opens));
        all.opening = all.opening.add(line.opening)?;
        all.came = all.came.add(line.came)?;
        all.went = all.went.add(line.went)?;
        all.revalued = all.revalued.add(line.revalued)?;
    }
    if !lines.is_empty() {
        all.name = "합계".to_string();
        report.totals = cells(&all, currency, false)?;
    }
    Ok(report)
}

fn day(params: &Vals, name: &str) -> Option<Date> {
    match params.value(name) {
        Value::Date(date) => Some(date),
        _ => None,
    }
}

/// Quantities of different products don't add up, so the totals leave them out.
fn cells(line: &Line, currency: i64, has_quantities: bool) -> Res<Vec<ReportCell>> {
    let count = |value: Dec| {
        if has_quantities {
            quantity(value)
        } else {
            ReportCell::Blank
        }
    };
    // A product that hasn't moved has no figures for it, so that those that have stand out.
    let moved = |quantity: Dec, amount: Dec| {
        if quantity.is_zero() && amount.is_zero() && has_quantities {
            (ReportCell::Blank, ReportCell::Blank)
        } else {
            (count(quantity), ReportCell::Money(amount, currency))
        }
    };
    let (came, came_amount) = moved(line.came.0, line.came.1);
    let (went, went_amount) = moved(line.went.0, line.went.1);
    let (_, revalued) = moved(Dec::ZERO, line.revalued);
    let closing = line.closing()?;
    Ok(vec![
        ReportCell::Text(line.name.clone()),
        count(line.opening.0),
        ReportCell::Money(line.opening.1, currency),
        came,
        came_amount,
        went,
        went_amount,
        revalued,
        count(closing.0),
        ReportCell::Money(closing.1, currency),
    ])
}

/// By product, in the order in which the products are listed.
fn lines(tx: &mut Tx, own: &Domain, since: Date, until: Date) -> Res<Vec<(i64, Line)>> {
    let mut lines: BTreeMap<i64, Line> = BTreeMap::new();
    let mut order = Vec::new();
    let everything = own.clone().and(field("date").le(until));
    for group in sums(tx, everything)? {
        order.push(group.0);
        let line = Line {
            name: group.1,
            ..Line::default()
        };
        lines.insert(group.0, line);
    }
    for (product, _, pair) in sums(tx, own.clone().and(field("date").lt(since)))? {
        if let Some(line) = lines.get_mut(&product) {
            line.opening = pair;
        }
    }
    let within = own
        .clone()
        .and(field("date").ge(since))
        .and(field("date").le(until));
    let came = within.clone().and(field("quantity").gt(Dec::ZERO));
    for (product, _, pair) in sums(tx, came)? {
        if let Some(line) = lines.get_mut(&product) {
            line.came = pair;
        }
    }
    let went = within.clone().and(field("quantity").lt(Dec::ZERO));
    for (product, _, pair) in sums(tx, went)? {
        if let Some(line) = lines.get_mut(&product) {
            line.went = pair.neg()?;
        }
    }
    for (product, _, pair) in sums(tx, within.and(field("quantity").eq(Dec::ZERO)))? {
        if let Some(line) = lines.get_mut(&product) {
            line.revalued = pair.1;
        }
    }
    let mut found = Vec::new();
    for product in order {
        if let Some(line) = lines.remove(&product) {
            found.push((product, line));
        }
    }
    Ok(found)
}

fn sums(tx: &mut Tx, domain: Domain) -> Res<Vec<(i64, String, Pair)>> {
    let mut found = Vec::new();
    for group in tx.group(
        value::MODEL,
        domain,
        &["product_id"],
        &["quantity", "total"],
    )? {
        let product = group.keys.first().and_then(|key| key.as_ref_id());
        if let (Some(product), [quantity, total]) = (product, group.sums.as_slice()) {
            let name = group.labels.first().cloned().unwrap_or_default();
            found.push((product, name, Pair(*quantity, *total)));
        }
    }
    Ok(found)
}

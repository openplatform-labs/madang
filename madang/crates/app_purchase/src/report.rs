//! What was bought in a period, from whom and of what. Amounts are without tax in the currency of the company.

mod products;
mod vendors;

use crate::{USER, line, refuse};
use mbase::{Date, Dec, Res};
use mkernel::*;
use mui::*;

pub(crate) fn screens(s: &mut Screens) {
    vendors::screens(s);
    products::screens(s);
}

/// A report shows 1,000 rows at most.
const MOST: usize = 990;

fn view(key: &str, title: &str, run: fn(&mut Tx, &Vals) -> Res<Report>) -> ReportView {
    ReportView::new(key, title, run)
        .stage(crate::screens::STAGE)
        .groups(&[USER])
        .param(
            Param::date("since", "시작일")
                .required()
                .default_with(months_ago),
        )
        .param(Param::date("until", "종료일").required().default_with(now))
}

/// Three months say something about a vendor, and one about nothing yet.
fn months_ago(tx: &mut Tx) -> Res<Input> {
    Ok(tx.today().add_months(-2)?.month_start().into())
}

fn now(tx: &mut Tx) -> Res<Input> {
    Ok(tx.today().into())
}

fn date_of(params: &Vals, name: &str) -> Option<Date> {
    match params.value(name) {
        Value::Date(date) => Some(date),
        _ => None,
    }
}

/// The items of the company that were ordered in the period.
fn ordered(tx: &mut Tx, params: &Vals) -> Res<Domain> {
    let until = date_of(params, "until").unwrap_or(tx.today());
    let Some(since) = date_of(params, "since") else {
        return Err(refuse("'시작일'을 적어 주십시오."));
    };
    if since > until {
        return Err(refuse("'시작일'은 종료일보다 늦을 수 없습니다."));
    }
    Ok(field("state")
        .eq("confirmed")
        .and(field("kind").eq("item"))
        .and(field("company_id").eq(tx.company()))
        .and(field("ordered_date").ge(since))
        .and(field("ordered_date").le(until)))
}

fn text(words: &str) -> ReportCell {
    ReportCell::Text(words.to_string())
}

/// So many of a hundred, or nothing if there is nothing to compare with.
fn percent(part: Dec, whole: Dec) -> Res<ReportCell> {
    if whole.is_zero() {
        return Ok(ReportCell::Blank);
    }
    Ok(ReportCell::Number(part.mul_div(Dec::from(100), whole)?))
}

fn items(domain: Domain, title: &str) -> Outcome {
    Outcome::OpenList {
        model: line::MODEL.to_string(),
        domain,
        title: title.to_string(),
    }
}

fn cut_note(count: usize) -> String {
    format!("줄이 {count}개여서 앞의 {MOST}개만 보입니다. 기간을 줄여 주십시오.")
}

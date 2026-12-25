//! What was sold, by whom and to whom, and what of it is invoiced. Counted with the rights of whoever looks, so
//! everybody gets the sums of what they can open.

mod invoicing;
mod sales;

use crate::STAGE;
use app_crm::OWN;
use app_crm::period::{since, until, within};
use mbase::{Dec, Res};
use mkernel::*;
use mui::*;

/// A report shows 1,000 rows at most.
const MOST: usize = 990;

pub(crate) fn screens(s: &mut Screens) {
    s.report(sales::view().stage(STAGE).groups(&[OWN]));
    s.report(invoicing::view().stage(STAGE).groups(&[OWN]));
}

/// The orders that were confirmed on the days of the report.
fn in_days(params: &Vals) -> Res<Domain> {
    Ok(field("confirmed_on")
        .is_set()
        .and(within(params, "confirmed_on")?))
}

fn count(number: usize) -> Res<ReportCell> {
    let number = i64::try_from(number).map_err(|_| mbase::Error::Overflow)?;
    Ok(ReportCell::Number(Dec::from_int(number)?))
}

/// So many of a hundred, or nothing if there is nothing to compare with.
fn percent(part: Dec, whole: Dec) -> Res<ReportCell> {
    if !whole.is_positive() {
        return Ok(ReportCell::Blank);
    }
    let share = part.mul_div(Dec::from(100), whole)?;
    Ok(ReportCell::Number(share.round_digits(1)?))
}

fn name_of(group: &Group) -> String {
    match group.labels.first() {
        Some(label) if !label.is_empty() => label.clone(),
        _ => "정하지 않음".to_string(),
    }
}

/// The records behind a row.
fn opens(model: &str, domain: Domain, title: &str) -> Outcome {
    Outcome::OpenList {
        model: model.to_string(),
        domain,
        title: title.to_string(),
    }
}

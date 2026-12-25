//! Figures about chances. They are counted with the rights of whoever looks, so everybody gets the sums of what they can
//! open.

mod forecast;
mod reasons;
mod results;

use crate::period::{since, until, within};
use crate::{OWN, lead};
use mbase::{Dec, Res};
use mkernel::*;
use mui::{Amount, ReportCell, Screens};

pub(crate) fn screens(s: &mut Screens) {
    s.report(forecast::view().stage("crm").groups(&[OWN]));
    s.report(results::view().stage("crm").groups(&[OWN]));
    s.report(reasons::view().stage("crm").groups(&[OWN]));
}

/// Chances of a kind that ended in these days. A day that isn't given is no limit.
fn ended(params: &Vals, states: &[&str]) -> Res<Domain> {
    let states: Vec<String> = states.iter().map(|state| state.to_string()).collect();
    Ok(field("state")
        .is_in(states)
        .and(within(params, "closed_on")?))
}

/// Amounts of different currencies are never added up.
#[derive(Debug, Default)]
struct Sums(Vec<Amount>);

impl Sums {
    fn add(&mut self, value: Dec, currency: Option<i64>) -> Res<()> {
        let Some(currency) = currency else {
            return Ok(());
        };
        match self.0.iter_mut().find(|sum| sum.currency == currency) {
            Some(sum) => sum.value = sum.value.add(value)?,
            None => self.0.push(Amount { value, currency }),
        }
        Ok(())
    }

    fn cell(self) -> ReportCell {
        ReportCell::Amounts(self.0)
    }
}

/// The list of the records behind a figure. It shows chances only, and so do the reports.
fn opens(domain: Domain, title: &str) -> Outcome {
    Outcome::OpenList {
        model: lead::MODEL.to_string(),
        domain,
        title: title.to_string(),
    }
}

fn count(number: usize) -> Res<ReportCell> {
    let number = i64::try_from(number).map_err(|_| mbase::Error::Overflow)?;
    Ok(ReportCell::Number(Dec::from_int(number)?))
}

/// `40.0` for two of five.
fn percent(part: usize, whole: usize) -> Res<ReportCell> {
    let (Ok(part), Ok(whole)) = (i64::try_from(part), i64::try_from(whole)) else {
        return Err(mbase::Error::Overflow);
    };
    if whole == 0 {
        return Ok(ReportCell::Blank);
    }
    let share = Dec::from_int(part)?.mul_div(Dec::from_int(100)?, Dec::from_int(whole)?)?;
    Ok(ReportCell::Number(share.round_digits(1)?))
}

fn name_of(group: &Group) -> String {
    match group.labels.first() {
        Some(label) if !label.is_empty() => label.clone(),
        _ => "정하지 않음".to_string(),
    }
}

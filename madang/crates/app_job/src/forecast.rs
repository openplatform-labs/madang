//! Where an element stands and where it will end: what is known, how far the work is, and what is still to come.

use crate::axis::{OF, SALE_LINE};
use crate::{budget, cost, element, outlook, progress};
use app_base::currency;
use mbase::{Date, Dec, Res};
use mcalc::money;
use mkernel::{Query, Tx, field};

/// One of the lowest elements, or several of them together. Without tax and in the currency of the company.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Forecast {
    pub known: cost::Figures,
    /// `None` while the project has no approved budget.
    pub budget: Option<Dec>,
    /// Weighed by the budgets. `None` where that can't be said.
    pub percent: Option<Dec>,
    /// What the finished part of the work may have cost: the budget times the progress.
    pub earned: Option<Dec>,
    /// What is still to come. `None` if nobody can say it: there is neither a budget nor anybody's word.
    pub rest: Option<Dec>,
    /// Somebody has said it, and it isn't worked out from the budget.
    pub is_said: bool,
    /// What the customer has ordered.
    pub contract: Dec,
    /// One of them costs more than its budget.
    pub is_over: bool,
}

impl Forecast {
    /// What it will have cost when it is finished.
    pub fn end(&self) -> Res<Option<Dec>> {
        match self.rest {
            Some(rest) => self.known.all()?.add(rest).map(Some),
            None => Ok(None),
        }
    }

    /// What will be left of the contract.
    pub fn profit(&self) -> Res<Option<Dec>> {
        match self.end()? {
            Some(end) if !self.contract.is_zero() => self.contract.sub(end).map(Some),
            _ => Ok(None),
        }
    }
}

/// Of one of the lowest elements, now or at the end of a day. Runs without the rights of the user, so whoever shows it
/// has to ask for these first.
pub fn forecast(tx: &mut Tx, element: i64, day: Option<Date>, step: Dec) -> Res<Forecast> {
    let known = cost::figures_on(tx, element, day)?;
    let budget = budget::of_day(tx, element, day)?;
    let percent = progress::standing(tx, element, day)?.percent;
    let earned = budget.map(|budget| money::percent_of(budget, percent, step));
    let said = outlook::said(tx, element, day)?;
    let all = known.all()?;
    let rest = if percent == Dec::from(progress::WHOLE) {
        Some(Dec::ZERO)
    } else {
        match said.or(budget) {
            Some(end) => Some(end.sub(all)?.max(Dec::ZERO)),
            None => None,
        }
    };
    Ok(Forecast {
        known,
        budget,
        percent: Some(percent),
        earned: earned.transpose()?,
        rest,
        is_said: said.is_some() && percent != Dec::from(progress::WHOLE),
        contract: contract(tx, element, day)?,
        is_over: budget.is_some_and(|budget| all > budget),
    })
}

/// The lowest elements together.
pub fn together(parts: &[Forecast]) -> Res<Forecast> {
    if let [only] = parts {
        return Ok(*only);
    }
    let mut all = Forecast {
        rest: Some(Dec::ZERO),
        ..Forecast::default()
    };
    for part in parts {
        all.known = all.known.add(&part.known)?;
        all.budget = plus(all.budget, part.budget)?;
        all.earned = plus(all.earned, part.earned)?;
        // What one of them will still need is unknown, so the sum is too.
        all.rest = match (all.rest, part.rest) {
            (Some(one), Some(other)) => Some(one.add(other)?),
            _ => None,
        };
        all.contract = all.contract.add(part.contract)?;
        all.is_said |= part.is_said;
        all.is_over |= part.is_over;
    }
    all.percent = match all.earned.zip(all.budget) {
        Some((earned, budget)) if budget.is_positive() => {
            let percent = earned.mul_div(Dec::from(progress::WHOLE), budget)?;
            Some(money::round(percent, Dec::parse("0.01")?)?)
        }
        _ => None,
    };
    Ok(all)
}

/// How far a whole project is.
pub(crate) fn percent_of_job(tx: &mut Tx, job: i64) -> Res<Option<Dec>> {
    tx.sudo(|tx| {
        let step = step_of(tx, job)?;
        let own = field("job_id").eq(job).and(field("is_leaf").eq(true));
        let mut parts = Vec::new();
        for element in tx.page(element::MODEL, &Query::new(own).archived())? {
            parts.push(forecast(tx, element, None, step)?);
        }
        Ok(together(&parts)?.percent)
    })
}

fn plus(one: Option<Dec>, other: Option<Dec>) -> Res<Option<Dec>> {
    match (one, other) {
        (Some(one), Some(other)) => one.add(other).map(Some),
        (one, other) => Ok(one.or(other)),
    }
}

/// The smallest amount in the currency of a project's company.
pub(crate) fn step_of(tx: &mut Tx, job: i64) -> Res<Dec> {
    match tx.link(crate::job::MODEL, job, "company_id.currency_id")? {
        Some(currency) => currency::step(tx, currency),
        None => Ok(Dec::ONE),
    }
}

fn contract(tx: &mut Tx, element: i64, day: Option<Date>) -> Res<Dec> {
    tx.sudo(|tx| {
        let mut own = field(OF)
            .eq(element)
            .and(field("order_id.state").eq("confirmed"));
        if let Some(day) = day {
            own = own.and(field("order_id.confirmed_on").le(day));
        }
        let own = tx.search(SALE_LINE, own)?;
        tx.sum(SALE_LINE, &own, "book_untaxed")
    })
}

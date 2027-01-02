//! Which segment a line is of. What a line comes from decides before its project, and this before the first segments.

use crate::axis::OF;
use crate::{first, settings, shift};
use app_account::entry::LINE;
use app_account::settings::MODEL as SETTINGS;
use app_base::product;
use app_hr::{department, employee};
use app_purchase::{bill, gap, receipt};
use app_stock::{moves, value};
use mbase::Res;
use mkernel::*;

/// The types of accounts that make the result of a company. Only their lines are counted.
pub const RESULT: [&str; 6] = [
    "revenue",
    "cost_of_sales",
    "expense",
    "other_income",
    "other_expense",
    "income_tax",
];

const SOLD: &str = "sale_line_id";
/// Lines of the ledger that a line may take back.
const TAKEN_BACK: [&str; 2] = ["refund_of", "mirror_of_id"];
/// Lines of orders that a line of the ledger may come from.
const ORDERED: [&str; 3] = [bill::LINK, SOLD, gap::COST];
const MOVE_SOURCES: [&str; 3] = ["return_of_id", receipt::LINK, SOLD];

/// For `Field::reads` of the computations that come here.
pub(crate) const READS: [&str; 10] = [
    first::MODEL,
    SETTINGS,
    employee::MODEL,
    department::MODEL,
    product::CATEGORY,
    product::MODEL,
    product::TEMPLATE,
    app_job::job::MODEL,
    app_job::element::MODEL,
    value::MODEL,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Found {
    /// Not a line that has a segment.
    Uncounted,
    /// The line has this one or none, and nobody may choose.
    Fixed(Option<i64>),
    /// A first one, if there is any.
    Free(Option<i64>),
}

impl Found {
    pub(crate) fn segment(self) -> Option<i64> {
        match self {
            Found::Uncounted => None,
            Found::Fixed(segment) | Found::Free(segment) => segment,
        }
    }
}

/// The settings of the company and the day on which it begins with segments, if it does.
fn begun(tx: &mut Tx, company: Option<i64>) -> Res<Option<(i64, i64, mbase::Date)>> {
    let Some(company) = company else {
        return Ok(None);
    };
    let Some(settings) = tx.find(SETTINGS, field("company_id").eq(company))? else {
        return Ok(None);
    };
    let since = tx.date(SETTINGS, settings, settings::SINCE)?;
    Ok(since.map(|since| (company, settings, since)))
}

/// Orders have a segment as soon as the company has a day, since they may come into the books after it.
pub(crate) fn of_order_line(tx: &mut Tx, model: &str, id: i64) -> Res<Found> {
    let company = tx.link(model, id, "order_id.company_id")?;
    let Some((company, _, _)) = begun(tx, company)? else {
        return Ok(Found::Free(None));
    };
    if let Some(found) = of_project(tx, model, id)? {
        return Ok(found);
    }
    let own = of_product_at(tx, model, id, company)?;
    if own.is_some() {
        return Ok(Found::Free(own));
    }
    let user = tx.link(model, id, "order_id.user_id")?;
    let user = user.or(writer(tx, model, id)?);
    Ok(Found::Free(of_person(tx, user, company)?))
}

pub(crate) fn of_move(tx: &mut Tx, id: i64) -> Res<Found> {
    let mut comes_from = false;
    for by in MOVE_SOURCES {
        if tx.link(moves::MODEL, id, by)?.is_some() {
            comes_from = true;
            let own = tx.link(moves::MODEL, id, &format!("{by}.{OF}"))?;
            if own.is_some() {
                return Ok(Found::Fixed(own));
            }
        }
    }
    let company = tx.link(moves::MODEL, id, "company_id")?;
    let begun = begun(tx, company)?;
    let Some((company, _, _)) = begun.filter(|_| !comes_from) else {
        return Ok(Found::Fixed(None));
    };
    if let Some(found) = of_project(tx, moves::MODEL, id)? {
        return Ok(found);
    }
    Ok(Found::Fixed(of_product_at(tx, moves::MODEL, id, company)?))
}

pub(crate) fn of_line(tx: &mut Tx, id: i64) -> Res<Found> {
    if tx.link(LINE, id, shift::MOVED)?.is_some() {
        return Ok(Found::Fixed(tx.link(LINE, id, OF)?));
    }
    let company = tx.link(LINE, id, "company_id")?;
    let date = tx.date(LINE, id, "date")?;
    let begun = begun(tx, company)?;
    let Some((company, settings, _)) =
        begun.filter(|(_, _, since)| date.is_none_or(|date| date >= *since))
    else {
        return Ok(Found::Uncounted);
    };
    if !is_counted(tx, id)? {
        return Ok(Found::Uncounted);
    }
    if let Some(found) = of_source(tx, id)? {
        return Ok(found);
    }
    let common = tx.link(SETTINGS, settings, settings::COMMON)?;
    if tx.flag(LINE, id, "move_id.is_exchange")? {
        return Ok(Found::Fixed(common));
    }
    let values = tx.links(LINE, id, "move_id.stock_value_ids")?;
    if !values.is_empty() {
        return Ok(Found::Fixed(of_values(tx, id, &values, company, common)?));
    }
    if let Some(found) = of_project(tx, LINE, id)? {
        return Ok(found);
    }
    let mut own = of_product_at(tx, LINE, id, company)?;
    if own.is_none() {
        let user = writer(tx, LINE, id)?;
        own = of_person(tx, user, company)?;
    }
    if own.is_none()
        && let Some(account) = tx.link(LINE, id, "account_id")?
    {
        own = first_of(tx, "account_id", account, company)?;
    }
    Ok(Found::Free(own))
}

/// Items of bills for goods have one too, though they are no cost yet: the gap between two prices takes it from there.
fn is_counted(tx: &mut Tx, id: i64) -> Res<bool> {
    let is_result = RESULT.contains(&tx.text(LINE, id, "account_type")?.as_str());
    let is_item =
        tx.link(LINE, id, "item_of")?.is_some() && tx.text(LINE, id, "kind")?.as_str() == "item";
    Ok(is_result || is_item)
}

fn of_source(tx: &mut Tx, id: i64) -> Res<Option<Found>> {
    // The order may have been delivered before anybody gave it a segment. Then it has none for good, and only whoever
    // writes the invoice can still say one.
    let is_item = tx.link(LINE, id, "item_of")?.is_some();
    let mut is_open = false;
    let mut takes_back = false;
    let mut comes_from = false;
    for by in TAKEN_BACK {
        if let Some(line) = tx.link(LINE, id, by)? {
            comes_from = true;
            takes_back = true;
            let own = shift::stands(tx, line)?;
            if own.is_some() {
                return Ok(Some(Found::Fixed(own)));
            }
        }
    }
    for by in ORDERED {
        if tx.link(LINE, id, by)?.is_some() {
            comes_from = true;
            is_open |= is_item;
            let own = tx.link(LINE, id, &format!("{by}.{OF}"))?;
            if own.is_some() {
                return Ok(Some(Found::Fixed(own)));
            }
        }
    }
    // What takes back a line without one has none either, or the two would not go up against each other.
    Ok(comes_from.then_some(if is_open && !takes_back {
        Found::Free(None)
    } else {
        Found::Fixed(None)
    }))
}

/// An entry of the stock. If it stands for several changes that aren't of the same segment, nobody can say.
fn of_values(
    tx: &mut Tx,
    id: i64,
    values: &[i64],
    company: i64,
    common: Option<i64>,
) -> Res<Option<i64>> {
    let mut found: Option<Option<i64>> = None;
    for change in values {
        let own = of_value(tx, id, *change, company, common)?;
        if found.is_some_and(|found| found != own) {
            return Ok(None);
        }
        found = Some(own);
    }
    Ok(found.flatten())
}

fn of_value(
    tx: &mut Tx,
    id: i64,
    change: i64,
    company: i64,
    common: Option<i64>,
) -> Res<Option<i64>> {
    // What comes back goes where its cost is by now.
    if let Some(went) = tx.link(value::MODEL, change, "move_id.return_of_id")?
        && let Some(account) = tx.link(LINE, id, "account_id")?
    {
        let cost = field("move_id.stock_value_ids.move_id")
            .eq(went)
            .and(field("account_id").eq(account))
            .and(field("state").eq("posted"));
        if let Some(cost) = tx.find(LINE, cost)? {
            let own = shift::stands(tx, cost)?;
            if own.is_some() {
                return Ok(own);
            }
        }
    }
    let own = tx.link(value::MODEL, change, &format!("move_id.{OF}"))?;
    if own.is_some() {
        return Ok(own);
    }
    if let Some(product) = tx.link(value::MODEL, change, "product_id")? {
        let own = of_product(tx, product, company)?;
        if own.is_some() {
            return Ok(own);
        }
    }
    // Nobody knows whose they are, but not for lack of somebody to ask.
    let kind = tx.text(value::MODEL, change, "kind")?;
    Ok(common.filter(|_| matches!(kind.as_str(), "loss" | "revalue")))
}

/// A project without a segment says nothing.
fn of_project(tx: &mut Tx, model: &str, id: i64) -> Res<Option<Found>> {
    let own = tx.link(model, id, &format!("{}.job_id.{OF}", app_job::OF))?;
    Ok(own.map(|own| Found::Fixed(Some(own))))
}

fn of_product_at(tx: &mut Tx, model: &str, id: i64, company: i64) -> Res<Option<i64>> {
    match tx.link(model, id, "product_id")? {
        Some(product) => of_product(tx, product, company),
        None => Ok(None),
    }
}

fn of_product(tx: &mut Tx, product: i64, company: i64) -> Res<Option<i64>> {
    let Some(category) = tx.link(product::MODEL, product, "category_id")? else {
        return Ok(None);
    };
    for category in product::category_path(tx, category)? {
        let own = first_of(tx, "category_id", category, company)?;
        if own.is_some() {
            return Ok(own);
        }
    }
    Ok(None)
}

/// Who has written it, as far as it was a person.
fn writer(tx: &mut Tx, model: &str, id: i64) -> Res<Option<i64>> {
    let writer = tx.link(model, id, "create_uid")?;
    Ok(writer.or(if tx.is_program() {
        None
    } else {
        Some(tx.uid())
    }))
}

fn of_person(tx: &mut Tx, user: Option<i64>, company: i64) -> Res<Option<i64>> {
    let Some(user) = user else {
        return Ok(None);
    };
    let own = field("user_id")
        .eq(user)
        .and(field("company_id").eq(company));
    let Some(employee) = tx.find(employee::MODEL, own)? else {
        return Ok(None);
    };
    let mut next = tx.link(employee::MODEL, employee, "department_id")?;
    while let Some(department) = next {
        let own = first_of(tx, "department_id", department, company)?;
        if own.is_some() {
            return Ok(own);
        }
        next = tx.link(department::MODEL, department, "parent_id")?;
    }
    Ok(None)
}

fn first_of(tx: &mut Tx, by: &str, id: i64, company: i64) -> Res<Option<i64>> {
    let own = field(by).eq(id).and(field("company_id").eq(company));
    match tx.find(first::MODEL, own)? {
        Some(first) => tx.link(first::MODEL, first, OF),
        None => Ok(None),
    }
}

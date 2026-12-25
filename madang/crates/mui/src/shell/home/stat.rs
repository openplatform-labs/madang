use crate::ask::Ask;
use crate::format;
use crate::list::{self, chosen, facets};
use crate::place::Place;
use crate::screen::may_visit;
use crate::views::{Stat, StatSource, StatValue};
use mbase::Res;
use mkernel::Tx;

/// A figure of the home screen, with `text` ready to be shown. `None` if it isn't for this user.
pub fn figure(ask: &Ask, tx: &mut Tx, stat: &Stat) -> Res<Option<StatValue>> {
    if !list::in_one_of(tx, &stat.groups)? {
        return Ok(None);
    }
    let found = match &stat.source {
        StatSource::List { list, facets, sum } => matches(ask, tx, list, facets, sum.as_deref())?,
        StatSource::Computed(compute) => compute(tx)?,
    };
    let Some(mut value) = found else {
        return Ok(None);
    };
    if !value.amounts.is_empty() {
        value.text = format::amounts(tx, &value.amounts)?;
    }
    if value.text.is_empty() {
        value.text = "0".to_string();
    }
    if !value.location.is_empty() && !may_visit(ask, tx, &Place::parse(&value.location)?)? {
        value.location.clear();
    }
    Ok(Some(value))
}

/// How many records of a list there are, or what a field of theirs adds up to.
fn matches(
    ask: &Ask,
    tx: &mut Tx,
    key: &str,
    facets: &[String],
    sum: Option<&str>,
) -> Res<Option<StatValue>> {
    let view = ask.views.list(key)?;
    if !list::may_see(tx, view)? {
        return Ok(None);
    }
    let condition = facets::trusted(tx, view, facets)?;
    let text = match sum {
        Some(path) if !tx.may_see(&view.model, path)? => return Ok(None),
        Some(path) => {
            let sums = format::sums(tx, &view.model, &condition, path)?;
            format::sums_text(tx, &view.model, path, &sums)?
        }
        None => format!("{}건", tx.count(&view.model, condition)?),
    };
    let location = if chosen::offers_all(tx, view, facets)? {
        Place::list_with(key, facets).location()
    } else {
        String::new()
    };
    Ok(Some(StatValue {
        text,
        location,
        ..StatValue::default()
    }))
}

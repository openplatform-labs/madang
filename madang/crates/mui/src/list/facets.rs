//! From the ids that the browser sends to the condition of a list. Finished: the home screen and the command line use it
//! too.

use crate::ask::Ask;
use crate::place::ListQuery;
use crate::spot::{options, spot};
use crate::views::{Condition, ListView};
use mbase::{Error, Res};
use mkernel::{Domain, Registry, Tx, field};
use std::collections::BTreeMap;

/// A facet as the user sees it. One of `facet_each` has become one for each option.
#[derive(Debug, Clone)]
pub struct Choice {
    pub id: String,
    pub label: String,
    pub group: String,
    condition: Condition,
}

/// All facets of a list in their order.
pub fn choices(registry: &Registry, view: &ListView) -> Res<Vec<Choice>> {
    let mut found = Vec::new();
    for facet in &view.facets {
        let Condition::Each(name) = &facet.condition else {
            found.push(Choice {
                id: facet.id.clone(),
                label: facet.label.clone(),
                group: facet.group.clone(),
                condition: facet.condition.clone(),
            });
            continue;
        };
        let at = spot(registry, &view.model, name)?;
        for (option, label) in options(at.field) {
            found.push(Choice {
                id: format!("{name}:{option}"),
                label: label.clone(),
                group: facet.group.clone(),
                condition: Condition::When(field(name).eq(option.as_str())),
            });
        }
    }
    Ok(found)
}

/// The records of a list with these facets, as the user may choose them: `or` within a group, `and` between groups.
pub fn condition(tx: &mut Tx, view: &ListView, chosen: &[String]) -> Res<Domain> {
    let known = choices(tx.registry(), view)?;
    let mut groups: BTreeMap<&str, Domain> = BTreeMap::new();
    for id in chosen {
        let choice = known.iter().find(|choice| choice.id == *id);
        let choice = choice.ok_or_else(|| Error::Invalid("없는 조건입니다.".to_string()))?;
        let part = match &choice.condition {
            Condition::When(domain) => domain.clone(),
            Condition::Computed(compute) => compute(tx)?,
            Condition::Each(_) => Domain::Nothing,
        };
        let joined = match groups.remove(choice.group.as_str()) {
            Some(others) => others.or(part),
            None => part,
        };
        groups.insert(choice.group.as_str(), joined);
    }
    let mut whole = view.only.clone();
    for part in groups.into_values() {
        whole = whole.and(part);
    }
    Ok(whole)
}

/// The same for work and figures that the program describes. They count by fields that the user can't see, too.
pub fn trusted(tx: &mut Tx, view: &ListView, chosen: &[String]) -> Res<Domain> {
    Ok(condition(tx, view, chosen)?.trusted())
}

/// Everything that the user has chosen: facets, words, and the condition of an `Outcome::OpenList`.
pub fn whole_condition(ask: &Ask, tx: &mut Tx, view: &ListView, query: &ListQuery) -> Res<Domain> {
    let chosen = query.facets.as_ref().unwrap_or(&view.selected);
    let mut whole = condition(tx, view, chosen)?.and(words(tx, &view.model, &query.words)?);
    if !query.kept.is_empty() {
        let kept = ask.desk.list(&query.kept)?;
        if kept.model != view.model {
            return Err(Error::Invalid("없는 조건입니다.".to_string()));
        }
        whole = whole.and(kept.domain);
    }
    Ok(whole)
}

/// Each word has to be in one of the fields that `search_by` names and the user may see.
fn words(tx: &mut Tx, model: &str, text: &str) -> Res<Domain> {
    let mut paths = Vec::new();
    for path in tx.registry().model(model)?.search_by() {
        if tx.may_see(model, path)? {
            paths.push(path);
        }
    }
    let mut whole = Domain::All;
    for word in text.split_whitespace() {
        let mut any = Domain::Nothing;
        for path in &paths {
            any = any.or(field(path).contains(word));
        }
        whole = whole.and(any);
    }
    Ok(whole)
}

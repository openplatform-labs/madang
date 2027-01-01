//! From the ids that the browser sends to the condition of a list. Finished: the home screen and the command line use it
//! too.

use crate::ask::Ask;
use crate::extras;
use crate::place::ListQuery;
use crate::spot::{options, spot};
use crate::views::{Condition, ListView};
use mbase::{Error, Res};
use mkernel::{Domain, Extra, ExtraKind, ExtraTest, Tx, field};
use std::collections::BTreeMap;

/// A facet as the user sees it. One of `facet_each` has become one for each option.
#[derive(Debug, Clone)]
pub struct Choice {
    pub id: String,
    pub label: String,
    pub group: String,
    condition: Test,
}

#[derive(Debug, Clone)]
enum Test {
    Listed(Condition),
    /// Of something that the company has added.
    Extra(Extra, ExtraTest),
}

impl Choice {
    /// Whether everybody may use it who sees the list. The others are tried out first.
    pub fn is_open(&self) -> bool {
        matches!(self.condition, Test::Extra(..))
    }
}

/// All facets of a list in their order, and behind them those for what the company has added.
pub fn choices(tx: &mut Tx, view: &ListView) -> Res<Vec<Choice>> {
    let mut found = listed(tx, view)?;
    for extra in extras::in_lists(tx, &view.model)? {
        found.extend(of_extra(&extra));
    }
    Ok(found)
}

/// One for each option, or whether there is anything in it. A text, a number and a day are found by words.
fn of_extra(extra: &Extra) -> Vec<Choice> {
    let key = extras::key(extra);
    let choice = |id: &str, label: &str, test: ExtraTest| Choice {
        id: format!("{key}:{id}"),
        label: format!("{}: {label}", extra.name),
        group: key.clone(),
        condition: Test::Extra(extra.clone(), test),
    };
    let mut found = Vec::new();
    match &extra.kind {
        ExtraKind::Choice(options) => {
            for (id, name) in options {
                found.push(choice(&id.to_string(), name, ExtraTest::Is(*id)));
            }
        }
        _ => found.push(choice("filled", "있음", ExtraTest::Filled)),
    }
    found.push(choice("empty", "없음", ExtraTest::Empty));
    found
}

fn listed(tx: &Tx, view: &ListView) -> Res<Vec<Choice>> {
    let registry = tx.registry();
    let mut found = Vec::new();
    for facet in &view.facets {
        let Condition::Each(name) = &facet.condition else {
            found.push(Choice {
                id: facet.id.clone(),
                label: facet.label.clone(),
                group: facet.group.clone(),
                condition: Test::Listed(facet.condition.clone()),
            });
            continue;
        };
        let at = spot(registry, &view.model, name)?;
        for (option, label) in options(at.field) {
            found.push(Choice {
                id: format!("{name}:{option}"),
                label: label.clone(),
                group: facet.group.clone(),
                condition: Test::Listed(Condition::When(field(name).eq(option.as_str()))),
            });
        }
    }
    Ok(found)
}

/// The records of a list with these facets, as the user may choose them: `or` within a group, `and` between groups.
pub fn condition(tx: &mut Tx, view: &ListView, chosen: &[String]) -> Res<Domain> {
    let known = if chosen.iter().any(|id| extras::is_key(id)) {
        choices(tx, view)?
    } else {
        listed(tx, view)?
    };
    let mut groups: BTreeMap<&str, Domain> = BTreeMap::new();
    for id in chosen {
        let choice = known.iter().find(|choice| choice.id == *id);
        let choice = choice.ok_or_else(|| Error::Invalid("없는 조건입니다.".to_string()))?;
        let part = match &choice.condition {
            Test::Listed(Condition::When(domain)) => domain.clone(),
            Test::Listed(Condition::Computed(compute)) => compute(tx)?,
            Test::Listed(Condition::Each(_)) => Domain::Nothing,
            Test::Extra(extra, test) => tx.extra_domain(&view.model, extra, *test)?,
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

/// Each word has to be in one of the fields that `search_by` names and the user may see, or in what the company has added.
fn words(tx: &mut Tx, model: &str, text: &str) -> Res<Domain> {
    let mut paths = Vec::new();
    for path in tx.registry().model(model)?.search_by() {
        if tx.may_see(model, path)? {
            paths.push(path);
        }
    }
    if text.is_empty() {
        return Ok(Domain::All);
    }
    let added = tx.extras(model)?;
    let mut whole = Domain::All;
    for word in text.split_whitespace() {
        let mut any = Domain::Nothing;
        for path in &paths {
            any = any.or(field(path).contains(word));
        }
        if !added.is_empty() {
            any = any.or(tx.extra_words(model, &added, word)?);
        }
        whole = whole.and(any);
    }
    Ok(whole)
}

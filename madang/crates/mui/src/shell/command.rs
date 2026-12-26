//! The one field at the top that finds records and screens and starts new documents.

use super::errors;
use crate::a2ui::{CommandHit, CommandKind};
use crate::ask::Ask;
use crate::list::{self, facets};
use crate::place::{FormPlace, ListQuery, Place};
use crate::screen::may_visit;
use crate::views::{ListView, NEW, Views};
use crate::{format, report};
use mbase::text::{Needle, truncate};
use mbase::{Error, Res};
use mkernel::{Query, Tx};
use std::collections::BTreeSet;

/// The id of a hit is the address that it leads to, so running one is `What::Go`. Without words it suggests the screens.
/// The hits: lists, reports and `Views::commands` by name, "새 .." for every list with a button for it, and records of
/// the lists that are searched. The best ones come first, and records always get their share.
pub fn search(ask: &Ask, tx: &mut Tx, words: &str, limit: usize) -> Res<Vec<CommandHit>> {
    let wanted = Wanted::new(words);
    let mut screens = screens(ask, tx)?;
    if wanted.is_empty() {
        screens.truncate(limit);
        return Ok(screens);
    }
    screens.extend(new_documents(ask, tx)?);
    let mut screens: Vec<(Fit, CommandHit)> = screens
        .into_iter()
        .filter_map(|hit| Some((wanted.fit(&hit.label, &hit.detail)?, hit)))
        .collect();
    screens.sort_by_key(|(fit, _)| *fit);
    let mut records = records(ask, tx, &wanted, words, limit)?;
    let room = limit.saturating_sub(records.len()).max(limit.div_ceil(2));
    screens.truncate(room);
    records.truncate(limit.saturating_sub(screens.len()));
    screens.extend(records);
    screens.sort_by_key(|(fit, _)| *fit);
    // An entry of a module may lead to the plain list, and the browser tells the hits apart by their ids.
    let mut seen = BTreeSet::new();
    screens.retain(|(_, hit)| seen.insert(hit.id.clone()));
    Ok(screens.into_iter().map(|(_, hit)| hit).collect())
}

/// How well a name fits what was typed, the best one first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    Whole,
    /// The whole text of another field to search by, such as the barcode of goods.
    Code,
    Start,
    Inside,
    Elsewhere,
}

struct Wanted {
    whole: Needle,
    words: Vec<Needle>,
    chars: usize,
}

impl Wanted {
    fn new(text: &str) -> Wanted {
        let whole: String = text.split_whitespace().collect();
        Wanted {
            chars: whole.chars().count(),
            whole: Needle::new(&whole),
            words: text.split_whitespace().map(Needle::new).collect(),
        }
    }

    fn is_empty(&self) -> bool {
        self.whole.is_empty()
    }

    /// `None` if a word is neither in the label nor in the detail. Spaces don't matter: `새견적` finds `새 견적`.
    fn fit(&self, label: &str, detail: &str) -> Option<Fit> {
        let name: String = label.split_whitespace().collect();
        if self.whole.is_in(&name) {
            let start: String = name.chars().take(self.chars).collect();
            return Some(if start == name {
                Fit::Whole
            } else if self.whole.is_in(&start) {
                Fit::Start
            } else {
                Fit::Inside
            });
        }
        let is_there = |word: &Needle| word.is_in(label) || word.is_in(detail);
        self.words.iter().all(is_there).then_some(Fit::Elsewhere)
    }
}

/// "오늘", the entries of modules, and the lists and reports in the order of the rail.
fn screens(ask: &Ask, tx: &mut Tx) -> Res<Vec<CommandHit>> {
    let mut hits = vec![hit(&Place::Home, "오늘", CommandKind::Go, "")];
    for command in &ask.views.commands {
        let place = Place::parse(&command.location)?;
        if list::in_one_of(tx, &command.groups)? && may_visit(ask, tx, &place)? {
            hits.push(CommandHit {
                id: command.location.clone(),
                label: command.label.clone(),
                kind: CommandKind::Go,
                detail: command.detail.clone(),
            });
        }
    }
    let own = super::own_account(ask, tx)?;
    if !own.is_empty() {
        hits.push(CommandHit {
            id: own,
            label: "내 계정과 비밀번호".to_string(),
            kind: CommandKind::Go,
            detail: String::new(),
        });
    }
    for view in lists(ask.views) {
        if list::may_see(tx, view)? {
            let stage = stage(ask.views, &view.stage);
            hits.push(hit(
                &Place::list(&view.key),
                &view.title,
                CommandKind::Go,
                stage,
            ));
        }
    }
    for view in &ask.views.reports {
        if report::may_see(tx, view)? {
            let stage = stage(ask.views, &view.stage);
            hits.push(hit(
                &Place::report(&view.key),
                &view.title,
                CommandKind::Go,
                stage,
            ));
        }
    }
    Ok(hits)
}

/// One entry for each list with a button for a new record, if the user may make one.
fn new_documents(ask: &Ask, tx: &mut Tx) -> Res<Vec<CommandHit>> {
    let mut hits = Vec::new();
    let mut models = BTreeSet::new();
    for view in lists(ask.views) {
        let Some(button) = &view.new_button else {
            continue;
        };
        let place = Place::Form(FormPlace {
            model: view.model.clone(),
            id: None,
            list: view.key.clone(),
        });
        if !list::may_see(tx, view)? || !may_visit(ask, tx, &place)? {
            continue;
        }
        let is_usual = button == NEW;
        // A second list of the same records makes the same thing, unless it says otherwise.
        let is_first = models.insert(view.model.as_str());
        if is_usual && !is_first && view.defaults.is_empty() {
            continue;
        }
        let label = if is_usual {
            format!("새 {}", view.title)
        } else {
            button.clone()
        };
        let stage = stage(ask.views, &view.stage);
        hits.push(hit(&place, &label, CommandKind::New, stage));
    }
    Ok(hits)
}

/// Records of all lists that are searched. A record in two lists comes once.
fn records(
    ask: &Ask,
    tx: &mut Tx,
    wanted: &Wanted,
    words: &str,
    limit: usize,
) -> Res<Vec<(Fit, CommandHit)>> {
    let query = ListQuery {
        words: words.to_string(),
        facets: Some(Vec::new()),
        ..ListQuery::default()
    };
    let mut seen = BTreeSet::new();
    let mut ranked = Vec::new();
    for view in lists(ask.views) {
        if !view.is_searched {
            continue;
        }
        if !ask.views.forms.contains_key(&view.model) || !list::may_see(tx, view)? {
            continue;
        }
        let found = tx.attempt(|tx| matches(ask, tx, view, wanted, &query, limit));
        let found = match found {
            Ok(found) => found,
            Err(Error::Storage(text)) => return Err(Error::Storage(text)),
            // A list that fails must not take the others with it.
            Err(error) => {
                errors::note(&error);
                continue;
            }
        };
        for (place, (id, fit, hit)) in found.into_iter().enumerate() {
            if seen.insert((view.model.as_str(), id)) {
                ranked.push((fit, place, hit));
            }
        }
    }
    // The first of each list, then the second ones, so no list takes all the room.
    ranked.sort_by_key(|(fit, place, _)| (*fit, *place));
    ranked.truncate(limit);
    Ok(ranked.into_iter().map(|(fit, _, hit)| (fit, hit)).collect())
}

fn matches(
    ask: &Ask,
    tx: &mut Tx,
    view: &ListView,
    wanted: &Wanted,
    query: &ListQuery,
    limit: usize,
) -> Res<Vec<(i64, Fit, CommandHit)>> {
    let words = query.words.as_str();
    let condition = facets::whole_condition(ask, tx, view, query)?;
    let mut found = Vec::new();
    for id in tx.page(&view.model, &Query::new(condition).page(0, limit))? {
        let label = tx.label(&view.model, id)?;
        let mut fit = wanted.fit(&label, "").unwrap_or(Fit::Elsewhere);
        if fit != Fit::Whole && has_code(tx, view, id, words)? {
            fit = Fit::Code;
        }
        let mut detail = view.title.clone();
        if matches!(fit, Fit::Code | Fit::Elsewhere)
            && let Some(text) = reason(tx, view, wanted, id)?
        {
            detail = format!("{detail} · {text}");
        }
        let at = Place::Form(FormPlace {
            model: view.model.clone(),
            id: Some(id),
            list: view.key.clone(),
        });
        found.push((id, fit, hit(&at, &label, CommandKind::Record, &detail)));
    }
    Ok(found)
}

/// Whether a field of the record itself says just this. What a barcode scanner reads leads to the goods and not to
/// everything that has to do with them.
fn has_code(tx: &mut Tx, view: &ListView, id: i64, words: &str) -> Res<bool> {
    let paths = tx.registry().model(&view.model)?.search_by();
    for path in paths.iter().filter(|path| !path.contains('.')) {
        let text = format::text(tx, &view.model, id, path)?;
        if text.trim().to_lowercase() == words.trim().to_lowercase() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The text in which a word was found, for a record whose name doesn't have it.
fn reason(tx: &mut Tx, view: &ListView, wanted: &Wanted, id: i64) -> Res<Option<String>> {
    let paths = tx.registry().model(&view.model)?.search_by();
    for path in paths {
        let text = format::text(tx, &view.model, id, path)?;
        if wanted.words.iter().any(|word| word.is_in(&text)) {
            return Ok(Some(truncate(&text, 40)));
        }
    }
    Ok(None)
}

/// The lists in the order of the rail, and then those that aren't on it.
fn lists(views: &Views) -> Vec<&ListView> {
    let mut lists: Vec<&ListView> = views.lists.iter().collect();
    let place = |view: &&ListView| {
        let stage = views.stage(&view.stage);
        let found = views.stages.iter().position(|it| Some(it) == stage);
        found.unwrap_or(usize::MAX)
    };
    lists.sort_by_key(place);
    lists
}

fn stage<'v>(views: &'v Views, key: &str) -> &'v str {
    views.stage(key).map_or("", |stage| stage.label.as_str())
}

fn hit(place: &Place, label: &str, kind: CommandKind, detail: &str) -> CommandHit {
    CommandHit {
        id: place.location(),
        label: label.to_string(),
        kind,
        detail: detail.to_string(),
    }
}

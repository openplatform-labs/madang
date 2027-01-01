//! What a user has chosen on a list. All of it comes from the browser, in an address or in an event, so here it is held
//! against what the list offers to this user. Everything behind works with the result.

use crate::a2ui::Mode;
use crate::ask::Ask;
use crate::desk::KeptList;
use crate::extras;
use crate::list::{facets, may_see, table};
use crate::place::{ListPlace, ListQuery, Place};
use crate::spot::split_period;
use crate::typed;
use crate::views::ListView;
use mbase::{Error, Res};
use mkernel::{Domain, Tx, field};

/// Each open group is a search of its own.
const MAX_OPEN: usize = 20;

/// A list that the user may see, with choices that it offers.
#[derive(Debug, Clone)]
pub struct Chosen<'a> {
    pub view: &'a ListView,
    pub query: ListQuery,
    /// The facets that are on, also if the list has chosen them itself.
    pub facets: Vec<String>,
    /// The records that fit all choices.
    pub matches: Domain,
    /// The condition of an `Outcome::OpenList` or of a part of a chart.
    pub kept: Option<KeptList>,
}

impl Chosen<'_> {
    pub fn mode(&self) -> Mode {
        self.query.mode.unwrap_or(self.view.mode)
    }

    pub fn place(&self) -> Place {
        Place::List(ListPlace {
            key: self.view.key.clone(),
            query: self.query.clone(),
        })
    }

    /// Whether some records of the list may be missing because of what the user has chosen.
    pub fn is_narrowed(&self) -> bool {
        !self.query.words.is_empty() || !self.facets.is_empty() || self.kept.is_some()
    }
}

/// The list on which something has happened.
pub fn here<'a>(ask: &Ask<'a>, tx: &mut Tx) -> Res<Chosen<'a>> {
    match &ask.here {
        Place::List(place) => chosen(ask, tx, place),
        _ => Err(Error::Bug("the event did not happen on a list".to_string())),
    }
}

pub fn chosen<'a>(ask: &Ask<'a>, tx: &mut Tx, place: &ListPlace) -> Res<Chosen<'a>> {
    let view = ask.views.list(&place.key)?;
    if !may_see(tx, view)? {
        return Err(Error::NotFound("찾는 화면이 없습니다.".to_string()));
    }
    let given = &place.query;
    let mut query = ListQuery {
        words: typed::search(&given.words),
        facets: chosen_facets(tx, view, given.facets.as_deref())?,
        group: given.group.clone(),
        sort: given.sort.clone(),
        offset: given.offset,
        mode: mode(tx, view, given.mode)?,
        kept: given.kept.clone(),
        open: Vec::new(),
    };
    if !query.group.is_empty() && !groupings(tx, view)?.contains(&query.group) {
        return Err(unknown());
    }
    if !query.sort.is_empty() {
        check_sort(tx, view, &query.sort)?;
    }
    if !query.group.is_empty() {
        // The groups that were opened last.
        let older = given.open.len().saturating_sub(MAX_OPEN);
        query.open = given.open.iter().skip(older).cloned().collect();
    }
    let facets = match &query.facets {
        Some(facets) => facets.clone(),
        None => usual_facets(tx, view)?,
    };
    let all = ListQuery {
        facets: Some(facets.clone()),
        ..query.clone()
    };
    let matches = facets::whole_condition(ask, tx, view, &all)?;
    let kept = match query.kept.as_str() {
        "" => None,
        number => Some(ask.desk.list(number)?),
    };
    Ok(Chosen {
        view,
        query,
        facets,
        matches,
        kept,
    })
}

/// `None` if it is what the list chooses by itself, which keeps its address short. Each facet once, in the order of the
/// list.
fn chosen_facets(
    tx: &mut Tx,
    view: &ListView,
    given: Option<&[String]>,
) -> Res<Option<Vec<String>>> {
    let Some(given) = given else {
        return Ok(None);
    };
    let known = facets::choices(tx, view)?;
    if !given
        .iter()
        .all(|id| known.iter().any(|choice| choice.id == *id))
    {
        return Err(unknown());
    }
    let mut ids = Vec::new();
    for choice in known {
        if given.contains(&choice.id) {
            if !choice.is_open() && !offers(tx, view, &choice.id)? {
                return Err(unknown());
            }
            ids.push(choice.id);
        }
    }
    let usual = usual_facets(tx, view)?;
    let is_usual = usual.len() == ids.len() && usual.iter().all(|id| ids.contains(id));
    Ok((!is_usual).then_some(ids))
}

/// The facets that are on when the list opens, except for those that the user can't use.
pub fn usual_facets(tx: &mut Tx, view: &ListView) -> Res<Vec<String>> {
    let mut ids = Vec::new();
    for id in &view.selected {
        if offers(tx, view, id)? {
            ids.push(id.clone());
        }
    }
    Ok(ids)
}

/// Whether the user may use a facet: not if its condition looks at a field that is hidden from them, since the matches
/// would tell what is in it.
pub fn offers(tx: &mut Tx, view: &ListView, facet: &str) -> Res<bool> {
    let condition = facets::condition(tx, view, &[facet.to_string()])?;
    // No record has the id 0, so this only checks the condition.
    match tx.count(&view.model, field("id").eq(0i64).and(condition)) {
        Ok(_) => Ok(true),
        Err(Error::Access(_)) => Ok(false),
        Err(error) => Err(error),
    }
}

/// Whether the list can be opened with these facets. If not, no work and no figure must lead there.
pub fn offers_all(tx: &mut Tx, view: &ListView, facets: &[String]) -> Res<bool> {
    for facet in facets {
        if !offers(tx, view, facet)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The ways of `ListView::group_by` that the user may use, and the choices that the company has added.
pub fn groupings(tx: &mut Tx, view: &ListView) -> Res<Vec<String>> {
    let mut found = Vec::new();
    for text in &view.group_by {
        if tx.may_see(&view.model, split_period(text).0)? {
            found.push(text.clone());
        }
    }
    let added = extras::choices(tx, &view.model)?;
    found.extend(added.iter().map(extras::key));
    Ok(found)
}

fn check_sort(tx: &mut Tx, view: &ListView, sort: &str) -> Res<()> {
    let mut words = sort.split(' ');
    let (path, way, rest) = (words.next(), words.next(), words.next());
    match (path, way, rest) {
        (Some(path), Some("asc" | "desc"), None) if table::may_sort(tx, view, path)? => Ok(()),
        _ => Err(unknown()),
    }
}

/// `None` for the way in which the list opens.
fn mode(tx: &mut Tx, view: &ListView, given: Option<Mode>) -> Res<Option<Mode>> {
    let modes = modes(tx, view)?;
    let wanted = given.unwrap_or(view.mode);
    let shown = if modes.contains(&wanted) {
        wanted
    } else {
        Mode::Table
    };
    Ok((shown != view.mode).then_some(shown))
}

/// The ways to show the list that need nothing hidden from the user.
pub fn modes(tx: &mut Tx, view: &ListView) -> Res<Vec<Mode>> {
    let mut modes = Vec::new();
    for mode in view.modes() {
        if sees_all(tx, &view.model, &needed(tx, view, mode)?)? {
            modes.push(mode);
        }
    }
    Ok(modes)
}

fn needed(tx: &Tx, view: &ListView, mode: Mode) -> Res<Vec<String>> {
    let mut paths = Vec::new();
    if let (Mode::Board, Some(board)) = (mode, &view.board) {
        paths.push(board.by.clone());
    }
    if let (Mode::Chart, Some(chart)) = (mode, &view.chart) {
        for text in [&chart.by].into_iter().chain(&chart.series) {
            paths.push(split_period(text).0.to_string());
        }
        if let Some(sum) = &chart.sum {
            paths.push(sum.clone());
            paths.extend(tx.registry().currency_path(&view.model, sum)?);
        }
    }
    if let (Mode::Gantt, Some(gantt)) = (mode, &view.gantt) {
        paths.extend([gantt.start.clone(), gantt.end.clone()]);
    }
    if let (Mode::Calendar, Some(calendar)) = (mode, &view.calendar) {
        paths.push(calendar.on.clone());
    }
    Ok(paths)
}

fn sees_all(tx: &mut Tx, model: &str, paths: &[String]) -> Res<bool> {
    for path in paths {
        if !tx.may_see(model, path)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The same words for what never was a choice and for what the user may not know about.
fn unknown() -> Error {
    Error::Invalid("없는 조건입니다.".to_string())
}

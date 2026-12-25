//! The documents that belong together, from the first contact to the money.

use super::header;
use crate::a2ui::{BadgeValue, FlowDoc, FlowStep, StepStatus};
use crate::ask::Ask;
use crate::format;
use crate::place::Place;
use crate::spot::{options, spot, target};
use crate::views::{FormView, Step, Track};
use mbase::Res;
use mkernel::{Access, Domain, Kind, Tx, field};

/// A step of an order with hundreds of deliveries shows the latest of them.
const MAX_DOCS: usize = 20;

/// The steps of the record, or of the one that `FormView::flow_of` leads to. Empty if there is no flow yet, that is, no
/// other document. A document that the user may not see is left out, and the record itself is marked as the current one.
pub fn steps(ask: &Ask, tx: &mut Tx, view: &FormView, id: i64) -> Res<Vec<FlowStep>> {
    let (root, root_id) = root(ask, tx, view, id)?;
    let current = (view.model.as_str(), id);
    let mut steps = Vec::new();
    for step in &root.steps {
        if step.path.is_empty() || is_for(tx, &root.model, &step.path)? {
            steps.push(one(ask, tx, root, root_id, step, current)?);
        }
    }
    if steps
        .iter()
        .flat_map(|step| &step.docs)
        .all(|doc| doc.current)
    {
        return Ok(Vec::new());
    }
    Ok(told(steps))
}

/// Without the steps that say nothing here.
fn told(steps: Vec<FlowStep>) -> Vec<FlowStep> {
    let mut found: Vec<FlowStep> = Vec::new();
    let mut later = false;
    for step in steps.into_iter().rev() {
        let is_empty = step.docs.is_empty();
        // The work went past an empty step, such as the delivery of a service.
        let is_passed = is_empty && later;
        later = later || !is_empty;
        if !is_passed && !(is_empty && step.hint.is_empty()) {
            found.push(step);
        }
    }
    found.reverse();
    found
}

/// Who can't read a kind of document doesn't learn where it stands either.
fn is_for(tx: &mut Tx, model: &str, path: &str) -> Res<bool> {
    if !tx.may_see(model, path)? {
        return Ok(false);
    }
    let documents = target(spot(tx.registry(), model, path)?.field)?;
    tx.may(documents, Access::Read)
}

/// The record whose flow this is.
fn root<'v>(ask: &Ask<'v>, tx: &mut Tx, view: &'v FormView, id: i64) -> Res<(&'v FormView, i64)> {
    for path in &view.flow_of {
        if !tx.may_see(&view.model, path)? {
            continue;
        }
        let model = target(spot(tx.registry(), &view.model, path)?.field)?;
        let Some(other) = ask.views.forms.get(model) else {
            continue;
        };
        for found in tx.sudo(|tx| tx.links(&view.model, id, path))? {
            if tx.may_record(model, found, Access::Read)? {
                return Ok((other, found));
            }
        }
    }
    Ok((view, id))
}

fn one(
    ask: &Ask,
    tx: &mut Tx,
    root: &FormView,
    id: i64,
    step: &Step,
    current: (&str, i64),
) -> Res<FlowStep> {
    let (model, found) = if step.path.is_empty() {
        (root.model.as_str(), vec![id])
    } else {
        let field = spot(tx.registry(), &root.model, &step.path)?.field;
        let found = tx.sudo(|tx| tx.links(&root.model, id, &step.path))?;
        (target(field)?, found)
    };
    let mut ids = Vec::new();
    for id in found {
        if tx.may_record(model, id, Access::Read)? {
            ids.push(id);
        }
    }
    // As they came into being, whatever the order of their lists is.
    ids.sort_unstable();
    let extra = ids.len().saturating_sub(MAX_DOCS);
    let mut docs = Vec::new();
    let mut open = 0usize;
    let mut done = 0usize;
    if let Some(view) = ask.views.forms.get(model) {
        for (place, id) in ids.into_iter().enumerate() {
            match is_done(tx, view, step, id)? {
                Some(true) => done = done.saturating_add(1),
                Some(false) => open = open.saturating_add(1),
                // It was cancelled, so it says nothing about the work.
                None => {}
            }
            if place >= extra || (model, id) == current {
                docs.push(doc(ask, tx, view, id, (model, id) == current)?);
            }
        }
    }
    Ok(FlowStep {
        id: step.id.clone(),
        label: step.label.clone(),
        status: match (open, done) {
            (0, 0) => StepStatus::Todo,
            (0, _) => StepStatus::Done,
            _ => StepStatus::Active,
        },
        docs,
        hint: step.hint.clone(),
    })
}

fn doc(ask: &Ask, tx: &mut Tx, view: &FormView, id: i64, is_current: bool) -> Res<FlowDoc> {
    let model = view.model.as_str();
    let state = match &view.track {
        Some(track) => header::state(ask, tx, view, track, id)?.unwrap_or_default(),
        None => BadgeValue::default(),
    };
    let amount = match &view.amount {
        Some((_, path)) => format::text_unless_zero(tx, model, id, path)?,
        None => String::new(),
    };
    let date = if view.date.is_empty() {
        String::new()
    } else {
        format::text(tx, model, id, &view.date)?
    };
    let title = header::title(tx, view, id)?;
    Ok(FlowDoc {
        id: format!("{model}/{id}"),
        title: header::title_beside(&title, &state.text).to_string(),
        state,
        amount,
        date,
        location: Place::form(model, Some(id)).location(),
        current: is_current,
    })
}

/// Whether the document is finished. `None` if it has left the usual way.
fn is_done(tx: &mut Tx, view: &FormView, step: &Step, id: i64) -> Res<Option<bool>> {
    let model = view.model.as_str();
    if let Some(track) = &view.track {
        for option in &track.off {
            let is_off = field(&track.field).eq(option.as_str());
            if tx.sudo(|tx| tx.matches(model, id, &is_off))? {
                return Ok(None);
            }
        }
    }
    let end = match (&step.done_when, &view.track) {
        (Some(condition), _) => condition.clone(),
        (None, Some(track)) => last_state(tx, view, track)?,
        // Without states, it is finished when it is there.
        (None, None) => Domain::All,
    };
    tx.sudo(|tx| tx.matches(model, id, &end)).map(Some)
}

/// The last state on the usual way.
fn last_state(tx: &Tx, view: &FormView, track: &Track) -> Res<Domain> {
    let at = spot(tx.registry(), &view.model, &track.field)?;
    if !matches!(at.field.kind, Kind::Choice(_)) {
        return Ok(Domain::Nothing);
    }
    let mut ways = options(at.field).iter().rev();
    let last = ways.find(|(option, _)| !track.off.contains(option));
    Ok(match last {
        Some((option, _)) => field(&track.field).eq(option.as_str()),
        None => Domain::Nothing,
    })
}

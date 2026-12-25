//! The work that waits: the first records of a list, each with its next action.

use crate::a2ui::{WorkAction, WorkItem};
use crate::ask::Ask;
use crate::desk::OpenDialog;
use crate::list::{self, chosen, facets, paging};
use crate::place::Place;
use crate::reply::Reply;
use crate::views::{ListView, Queue};
use crate::{act, button, dialog, format, screen};
use mbase::{Error, Res};
use mkernel::{Action, Query, Tx, vals};

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Work {
    /// The first few.
    pub items: Vec<WorkItem>,
    pub count: usize,
    /// The list with all of them, or empty if the user may not choose its conditions.
    pub location: String,
}

/// `None` if it isn't the work of the user.
pub fn work(ask: &Ask, tx: &mut Tx, queue: &Queue) -> Res<Option<Work>> {
    let view = ask.views.list(&queue.list)?;
    if !is_for(tx, queue, view)? {
        return Ok(None);
    }
    let order = if queue.sort.is_empty() {
        &view.sort
    } else {
        &queue.sort
    };
    let order = paging::visible_order(tx, &view.model, order)?;
    let query = Query::new(facets::trusted(tx, view, &queue.facets)?).order(&order);
    let found = tx.page(&view.model, &query)?;
    let mut items = Vec::new();
    for id in found.iter().take(queue.limit) {
        items.push(item(ask, tx, queue, &view.model, *id)?);
    }
    let mut location = String::new();
    if chosen::offers_all(tx, view, &queue.facets)? {
        location = Place::list_with(&queue.list, &queue.facets).location();
    }
    Ok(Some(Work {
        items,
        count: found.len(),
        location,
    }))
}

fn is_for(tx: &mut Tx, queue: &Queue, view: &ListView) -> Res<bool> {
    Ok(list::in_one_of(tx, &queue.groups)? && list::may_see(tx, view)?)
}

fn item(ask: &Ask, tx: &mut Tx, queue: &Queue, model: &str, id: i64) -> Res<WorkItem> {
    let due = if is_shown(tx, model, &queue.due)? {
        format::day(tx, model, id, &queue.due)?
    } else {
        None
    };
    let action = match next(tx, queue, model, id)? {
        Some(action) => Some(WorkAction {
            id: action.name.clone(),
            label: button::label(ask.views, tx, model, id, action)?,
        }),
        None => None,
    };
    Ok(WorkItem {
        id: id.to_string(),
        title: tx.label(model, id)?,
        location: Place::form(model, Some(id)).location(),
        sub: second_line(tx, queue, model, id)?,
        amount: match queue.amount.as_str() {
            "" => String::new(),
            path => format::text_unless_zero(tx, model, id, path)?,
        },
        due: due.map(|day| format::due(day, tx.today())),
        action,
    })
}

fn second_line(tx: &mut Tx, queue: &Queue, model: &str, id: i64) -> Res<String> {
    let mut parts = vec![shown(tx, model, id, &queue.second)?];
    if is_shown(tx, model, &queue.owner)? && tx.link(model, id, &queue.owner)? != Some(tx.uid()) {
        parts.push(shown(tx, model, id, &queue.owner)?);
    }
    parts.retain(|part| !part.is_empty());
    Ok(parts.join(" · "))
}

fn shown(tx: &mut Tx, model: &str, id: i64, path: &str) -> Res<String> {
    if !is_shown(tx, model, path)? {
        return Ok(String::new());
    }
    format::text(tx, model, id, path)
}

fn is_shown(tx: &mut Tx, model: &str, path: &str) -> Res<bool> {
    Ok(!path.is_empty() && tx.may_see(model, path)?)
}

/// The first action of the queue that the user can run on this record now.
fn next<'a>(tx: &mut Tx<'a>, queue: &Queue, model: &str, id: i64) -> Res<Option<&'a Action>> {
    for name in &queue.actions {
        if let Some(action) = offered(tx, model, id, name)? {
            return Ok(Some(action));
        }
    }
    Ok(None)
}

fn offered<'a>(tx: &mut Tx<'a>, model: &str, id: i64, name: &str) -> Res<Option<&'a Action>> {
    let actions = tx.actions(model, id)?;
    Ok(actions.into_iter().find(|action| action.name == name))
}

/// Runs the action of a queue on one of its records, or asks first: with the dialog that its button names, or with the
/// question of the action. The browser names the action, but only `Queue::actions` count.
pub fn run(
    ask: &Ask,
    tx: &mut Tx,
    reply: &mut Reply,
    queue: &str,
    id: i64,
    run: &act::Run,
) -> Res<()> {
    let gone = || Error::NotFound("찾는 할 일이 없습니다.".to_string());
    let mut queues = ask.views.queues.iter();
    let queue = queues.find(|known| known.id == queue).ok_or_else(gone)?;
    let view = ask.views.list(&queue.list)?;
    if !queue.actions.contains(&run.action) || !is_for(tx, queue, view)? {
        return Err(gone());
    }
    let model = view.model.as_str();
    screen::must_see(tx, model, id)?;
    if let Some(name) = ask.views.button(model, &run.action).asks {
        let open = OpenDialog {
            name,
            model: model.to_string(),
            ids: vec![id],
            args: vals! {},
            rows: Vec::new(),
            below: Place::Home,
        };
        return dialog::open(ask, tx, reply, open);
    }
    let is_answer = run.value == act::YES;
    if !is_answer
        && let Some(action) = offered(tx, model, id, &run.action)?
        && !action.question.is_empty()
    {
        let subject = tx.label(model, id)?;
        let yes = act::answer_queue(&queue.id, id, &action.name);
        dialog::question(ask, reply, model, action, subject, yes);
        return Ok(());
    }
    if is_answer {
        reply.close_dialog();
    }
    let outcome = tx.run_action(model, &run.action, &[id], &vals! {})?;
    screen::after(ask, tx, reply, model, &[id], outcome)
}

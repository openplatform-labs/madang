//! "오늘": figures, and the work that waits.

pub mod queue;
pub mod stat;

use super::{TODAY, errors};
use crate::a2ui::{
    Column, Id, Notice, PageHeader, Section, StatTile, SurfaceId, Tone, Ui, WorkQueue,
};
use crate::ask::Ask;
use crate::place::Place;
use crate::reply::{Page, Reply};
use crate::views::{Queue, Stat, StatValue};
use crate::{act, news, paths, todo};
use mbase::{Error, Res};
use mkernel::Tx;

const TITLE: &str = "오늘";
const FAILED: &str = "계산하지 못했습니다. 관리자에게 문의하십시오.";

/// A figure or a queue that isn't for this user is left out, and one that fails says so and leaves the others alone.
pub fn show(ask: &Ask, tx: &mut Tx, reply: &mut Reply) -> Res<()> {
    let mut ui = Ui::new();
    let today = tx.today();
    let date = format!("{} {}요일", today.korean(), today.weekday_korean());
    let date = ui.put(paths::today(), date);
    let mut parts = vec![ui.add("header", PageHeader::new(TITLE).note(date))];
    let mut tiles = Vec::new();
    for stat in &ask.views.stats {
        let found = card(tx, |tx| stat::figure(ask, tx, stat))?;
        tiles.extend(tile(&mut ui, stat, found));
    }
    let (mut decisions, mut others, mut idle) = (Vec::new(), Vec::new(), Vec::new());
    for queue in &ask.views.queues {
        let found = card(tx, |tx| queue::work(ask, tx, queue))?;
        let part = match &found {
            Card::Shown(work) if work.count == 0 => &mut idle,
            _ if queue.is_first => &mut decisions,
            _ => &mut others,
        };
        part.extend(waiting(&mut ui, queue, found));
    }
    let todos = card(tx, |tx| todo::own(ask, tx, &mut ui))?;
    let news = card(tx, |tx| news::own(ask, tx, &mut ui))?;
    let own = [("맡은 할 일", todos), ("알림", news)].map(|(title, found)| match found {
        Card::Shown(part) => Some(part),
        Card::Hidden => None,
        Card::Failed => Some(ui.add("queue", Notice::new(format!("{title}: {FAILED}").as_str()))),
    });
    let queues: Vec<Id> = own
        .into_iter()
        .flatten()
        .chain(decisions)
        .chain(others)
        .collect();
    if tiles.is_empty() && queues.is_empty() && idle.is_empty() {
        let hint = "메뉴에서 업무를 고르거나 위의 찾기에서 문서를 찾으십시오.";
        parts.push(ui.add("hint", Notice::new(hint)));
    }
    if !tiles.is_empty() {
        parts.push(ui.add("stats", Section::new(tiles).columns(4usize)));
    }
    if !queues.is_empty() {
        parts.push(ui.add("queues", Section::new(queues).columns(2usize)));
    }
    // Where there is nothing to do is what one reads last. The client makes a line of each.
    if !idle.is_empty() {
        parts.push(ui.add("idle", Section::new(idle).columns(3usize)));
    }
    reply.page(Page {
        place: Place::Home,
        title: TITLE.to_string(),
        active: TODAY.to_string(),
        surface: ui.surface(SurfaceId::Main, Column::new(parts)),
    });
    Ok(())
}

enum Card<T> {
    Shown(T),
    Hidden,
    Failed,
}

fn card<'a, T, F>(tx: &mut Tx<'a>, work: F) -> Res<Card<T>>
where
    F: FnOnce(&mut Tx<'a>) -> Res<Option<T>>,
{
    match tx.attempt(work) {
        Ok(Some(found)) => Ok(Card::Shown(found)),
        Ok(None) | Err(Error::Access(_)) => Ok(Card::Hidden),
        Err(Error::Storage(text)) => Err(Error::Storage(text)),
        Err(error) => {
            errors::note(&error);
            Ok(Card::Failed)
        }
    }
}

fn tile(ui: &mut Ui, stat: &Stat, found: Card<StatValue>) -> Option<Id> {
    let value = match found {
        Card::Shown(value) => value,
        Card::Hidden => return None,
        Card::Failed => StatValue {
            text: "-".to_string(),
            note: FAILED.to_string(),
            tone: Tone::Bad,
            ..StatValue::default()
        },
    };
    let text = ui.put(paths::stat(&stat.id, "value"), value.text);
    let mut tile = StatTile::new(stat.label.as_str(), text);
    if !value.note.is_empty() {
        let note = ui.put(paths::stat(&stat.id, "note"), value.note);
        tile = tile.note(note).tone(value.tone.as_str());
    }
    if value.trend.len() > 1 {
        tile = tile.trend(ui.put(paths::stat(&stat.id, "trend"), value.trend));
    }
    if !value.location.is_empty() {
        tile = tile.location(ui.put(paths::stat(&stat.id, "location"), value.location));
    }
    Some(ui.add("stat", tile))
}

fn waiting(ui: &mut Ui, queue: &Queue, found: Card<queue::Work>) -> Option<Id> {
    let (work, empty) = match found {
        Card::Shown(work) => (work, queue.empty.clone()),
        Card::Hidden => return None,
        Card::Failed => (queue::Work::default(), format!("{}: {FAILED}", queue.title)),
    };
    let count = ui.put(paths::queue(&queue.id, "count"), work.count);
    let items = ui.put(paths::queue(&queue.id, "items"), work.items);
    let mut part = WorkQueue::new(queue.title.as_str(), count, items)
        .empty_text(empty.as_str())
        .on_action(act::run_queue(&queue.id));
    if !work.location.is_empty() {
        part = part.location(work.location.as_str());
    }
    Some(ui.add("queue", part))
}

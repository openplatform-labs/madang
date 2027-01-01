//! Who follows a document, and "알림" on "오늘": what others have done with documents that one follows, and with what one
//! has to do. The words are read anew for each reader. To open a document is to have seen what is new about it.

use crate::a2ui::{At, Followers, Id, Ui, WorkAction, WorkItem, WorkQueue};
use crate::ask::Ask;
use crate::place::{FormPlace, Place};
use crate::reply::Reply;
use crate::screen::{may_visit, must_see};
use crate::{act, paths, shell, todo};
use mbase::{Error, Res};
use mkernel::{Close, News, Told, Tx};
use std::collections::BTreeMap;

/// Of the queue on "오늘".
const OWN: &str = "own_news";
/// Documents on "오늘". Once some are seen, others follow.
const MAX_OWN: usize = 20;
/// In characters, of one piece of news.
const MAX_WORDS: usize = 80;
/// By name, below a document. The others are counted.
const MAX_NAMES: usize = 5;

fn is_on() -> At<bool> {
    At::new("/follow/on")
}

fn names() -> At<String> {
    At::new("/follow/names")
}

/// The part of a document. Without a history and letters, nothing would ever be told.
pub fn beside(ask: &Ask, tx: &mut Tx, ui: &mut Ui, place: &FormPlace, id: i64) -> Res<Option<Id>> {
    let model = place.model.as_str();
    if !todo::is_offered(ask, model) {
        return Ok(None);
    }
    tx.see_record(model, id)?;
    if !tx.may_see_history(model)? && !tx.may_see_messages(model)? {
        return Ok(None);
    }
    let (on, told) = followers(tx, model, id)?;
    let (on, told) = (ui.put(is_on(), on), ui.put(names(), told));
    let part = Followers::new(on, told).on_toggle(act::follow(&Place::Form(place.clone())));
    Ok(Some(ui.add("followers", part)))
}

/// Whether the user is among them, and all of them in words.
fn followers(tx: &mut Tx, model: &str, id: i64) -> Res<(bool, String)> {
    let found = tx.followers(model, id)?;
    let is_on = found.iter().any(|(user, _)| *user == tx.uid());
    let more = found.len().saturating_sub(MAX_NAMES);
    let names: Vec<String> = found.into_iter().map(|(_, name)| name).collect();
    let mut told = names
        .iter()
        .take(MAX_NAMES)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    if more > 0 {
        told.push_str(&format!(" 외 {more}명"));
    }
    Ok((is_on, told))
}

/// It doesn't touch what somebody is typing on the document.
pub fn follow(ask: &Ask, tx: &mut Tx, reply: &mut Reply, place: &FormPlace, on: bool) -> Res<()> {
    let model = place.model.as_str();
    let id = match place.id {
        Some(id) if todo::is_offered(ask, model) => id,
        _ => {
            return Err(Error::Invalid(
                "저장한 문서만 따를 수 있습니다.".to_string(),
            ));
        }
    };
    must_see(tx, model, id)?;
    tx.follow_record(model, id, on)?;
    let (on, told) = followers(tx, model, id)?;
    reply.set(&is_on(), &on);
    reply.set(&names(), &told);
    Ok(())
}

/// The user has read it on "오늘" and doesn't need the document.
pub fn see(ask: &Ask, tx: &mut Tx, reply: &mut Reply, id: i64) -> Res<()> {
    tx.see_news(id)?;
    shell::home::show(ask, tx, reply)
}

/// How many documents have something new for this user. A figure that fails doesn't take the page with it.
pub fn count(ask: &Ask, tx: &mut Tx) -> Res<usize> {
    if !todo::is_office(ask) {
        return Ok(0);
    }
    match tx.attempt(|tx| Ok(by_document(tx.own_news()?).len())) {
        Err(Error::Storage(text)) => Err(Error::Storage(text)),
        Err(error) => {
            shell::errors::note(&error);
            Ok(0)
        }
        count => count,
    }
}

/// The latest of each document, and how many there are besides. The latest document comes first.
fn by_document(found: Vec<News>) -> Vec<(News, usize)> {
    let mut places: BTreeMap<(String, i64), usize> = BTreeMap::new();
    let mut all: Vec<(News, usize)> = Vec::new();
    for it in found {
        let place = *places
            .entry((it.model.clone(), it.record))
            .or_insert(all.len());
        match all.get_mut(place) {
            Some((_, more)) => *more = more.saturating_add(1),
            None => all.push((it, 0)),
        }
    }
    all
}

/// The part of "오늘". Nothing if there is nothing new.
pub fn own(ask: &Ask, tx: &mut Tx, ui: &mut Ui) -> Res<Option<Id>> {
    if !todo::is_office(ask) {
        return Ok(None);
    }
    let found = by_document(tx.own_news()?);
    if found.is_empty() {
        return Ok(None);
    }
    let count = ui.put(paths::queue(OWN, "count"), found.len());
    let mut items = Vec::new();
    for (it, more) in found.into_iter().take(MAX_OWN) {
        items.push(item(ask, tx, it, more)?);
    }
    let items = ui.put(paths::queue(OWN, "items"), items);
    let part = WorkQueue::new("알림", count, items).on_action(act::see_news());
    Ok(Some(ui.add("queue", part)))
}

fn item(ask: &Ask, tx: &mut Tx, it: News, more: usize) -> Res<WorkItem> {
    let form = Place::form(&it.model, Some(it.record));
    let location = if may_visit(ask, tx, &form)? {
        form.location()
    } else {
        String::new()
    };
    let label = &tx.registry().model(&it.model)?.label;
    let title = format!("{label} {}", tx.label(&it.model, it.record)?);
    let mut sub = format!("{}: {}", it.author, words(&it.what));
    if more > 0 {
        sub.push_str(&format!(" 외 {more}건"));
    }
    Ok(WorkItem {
        id: it.id.to_string(),
        title,
        location,
        sub,
        amount: String::new(),
        due: None,
        action: Some(WorkAction {
            id: act::SEEN.to_string(),
            label: "읽음".to_string(),
        }),
    })
}

fn words(what: &Told) -> String {
    let text = match what {
        Told::Note(body) => format!("메모 \"{}\"", line(body)),
        Told::Changed(changes) => changes
            .iter()
            .map(|it| match (it.old.is_empty(), it.new.is_empty()) {
                // What a company has added is never told.
                (true, true) => format!("{} 바꿈", it.label),
                (true, _) => format!("{} {}", it.label, line(&it.new)),
                (_, true) => format!("{} 비움", it.label),
                _ => format!("{} {} → {}", it.label, line(&it.old), line(&it.new)),
            })
            .collect::<Vec<_>>()
            .join(", "),
        Told::Rule(name) => format!("자동화 '{}'", line(name)),
        Told::Letter {
            other,
            subject,
            is_held,
        } => {
            let what = if *is_held {
                "확인할 답장"
            } else {
                "바깥 대화"
            };
            format!("{what} {} ({})", line(subject), line(other))
        }
        Told::Draft(true) => "부탁한 초안이 왔음".to_string(),
        Told::Draft(false) => "부탁한 초안을 못 씀".to_string(),
        Told::Given(what) => format!("할 일을 맡김 \"{what}\""),
        Told::Closed(what, Close::Done) => format!("할 일을 끝냄 \"{what}\""),
        Told::Closed(what, Close::Dropped) => format!("할 일을 그만둠 \"{what}\""),
    };
    shortened(&text)
}

fn line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn shortened(text: &str) -> String {
    let mut short: String = text.chars().take(MAX_WORDS).collect();
    if text.chars().nth(MAX_WORDS).is_some() {
        short.push('…');
    }
    short
}

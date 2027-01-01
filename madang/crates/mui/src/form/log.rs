//! The history of a record with the notes of its users, and among them what was said with people outside. The two come
//! from different models and different rights, and only stand together here.

use crate::a2ui::{At, BadgeValue, Change, EntryKind, TimelineEntry, Tone};
use crate::ask::Ask;
use crate::place::FormPlace;
use crate::reply::Reply;
use crate::screen::must_see;
use crate::typed;
use mbase::{Error, Res, Zone, text};
use mkernel::{Decide, Doubt, Held, LogEntry, Message, Settle, State, Tx, Way};

/// Older entries stay in the database.
const MAX_ENTRIES: usize = 200;
const MAX_MESSAGES: usize = 50;
/// Those that somebody has to decide about stay on the screen however old they are. Once some are decided, others follow.
const MAX_OPEN: usize = 100;
/// In characters. A letter may be long, and a screen has many of them.
const MAX_WORDS: usize = 4000;
/// Of the ids of messages, so that they differ from those of the history.
const MESSAGE: &str = "m";

/// Where the entries are in `main`.
pub fn place() -> At<Vec<TimelineEntry>> {
    At::new("/log")
}

/// The latest entry first.
pub fn entries(tx: &mut Tx, model: &str, id: i64) -> Res<Vec<TimelineEntry>> {
    let zone = tx.zone();
    let mut history = Vec::new();
    if tx.may_see_history(model)? {
        history = tx.latest_history(model, id, MAX_ENTRIES)?;
    }
    let mut messages = Vec::new();
    if tx.may_see_messages(model)? {
        messages = tx.messages(model, id, usize::MAX)?;
    }
    let may_send = tx.may_send_messages(model)?;
    let (mut shown, mut open) = (0_usize, 0_usize);
    messages.retain(|message| {
        shown = shown.saturating_add(1);
        let is_open = may_send && is_undecided(message);
        open = open.saturating_add(usize::from(is_open));
        shown <= MAX_MESSAGES || (is_open && open <= MAX_OPEN)
    });
    let mut all = Vec::new();
    // Both have the newest first. What was said comes above what was changed at the same time.
    let mut messages = messages.into_iter().peekable();
    for entry in history {
        while let Some(message) = messages.next_if(|it| it.at >= entry.at) {
            all.push(said(message, may_send, zone));
        }
        all.push(noted(entry, zone));
    }
    all.extend(messages.map(|message| said(message, may_send, zone)));
    Ok(all)
}

fn noted(mut entry: LogEntry, zone: Zone) -> TimelineEntry {
    let text = words(&entry);
    if entry.kind == "extra" {
        // They say only which it was, and the text has that.
        entry.changes.clear();
    }
    TimelineEntry {
        id: entry.id.to_string(),
        at: entry.at.map(|at| at.korean_in(zone)).unwrap_or_default(),
        kind: match entry.kind.as_str() {
            "note" => EntryKind::Note,
            "changed" => EntryKind::Change,
            _ => EntryKind::System,
        },
        text,
        author: entry.user,
        changes: entry
            .changes
            .into_iter()
            .map(|change| Change {
                label: change.label,
                from: change.old,
                to: change.new,
            })
            .collect(),
        ..TimelineEntry::default()
    }
}

/// Nobody but a person can say what is to become of it.
fn is_undecided(message: &Message) -> bool {
    if is_held(message) {
        return true;
    }
    let state = message.sending.as_ref().map(|sending| sending.state);
    matches!(state, Some(State::Unsure | State::Failed | State::Refused))
}

fn is_held(message: &Message) -> bool {
    let held = message.held.as_ref();
    held.is_some_and(|held| held.kept_by.is_empty())
}

/// Says it also after somebody has kept it: whoever reads it later should know.
fn doubt(held: &Held) -> String {
    let why = match held.doubt {
        Doubt::Unverified => "보낸 사람이 정말 이 주소인지 메일 서버가 확인하지 못했습니다.",
        Doubt::Stranger => "편지를 받은 사람과 다른 주소에서 왔습니다.",
        Doubt::Automatic => "사람이 쓴 답장이 아닙니다. 부재중 안내이거나 편지가 돌아온 것입니다.",
        Doubt::Late => "답장을 받는 기한이 지난 뒤에 왔습니다.",
    };
    if held.kept_by.is_empty() {
        return why.to_string();
    }
    format!("{why} {} 님이 대화에 붙였습니다.", held.kept_by)
}

fn said(message: Message, may_send: bool, zone: Zone) -> TimelineEntry {
    let held = may_send && is_held(&message);
    let undecided = may_send && !held && is_undecided(&message);
    let (kind, state, reason) = match message.sending {
        _ if message.letter.way == Way::In => {
            let reason = message.held.as_ref().map(doubt).unwrap_or_default();
            (EntryKind::Received, None, reason)
        }
        Some(sending) => (EntryKind::Sent, Some(sending.state), sending.reason),
        None => (EntryKind::Sent, None, String::new()),
    };
    TimelineEntry {
        id: format!("{MESSAGE}{}", message.id),
        kind,
        at: message.at.map(|at| at.korean_in(zone)).unwrap_or_default(),
        author: message.user,
        text: shortened(message.letter.body),
        other: message.letter.other,
        subject: message.letter.subject,
        state: if held {
            Some(BadgeValue {
                text: "확인할 답장".to_string(),
                tone: Tone::Warn,
            })
        } else {
            state.map(badge)
        },
        reason,
        undecided,
        held,
        changes: Vec::new(),
    }
}

fn badge(state: State) -> BadgeValue {
    let (text, tone) = match state {
        State::Waiting => ("보낼 차례를 기다림", Tone::Neutral),
        State::Taken => ("보내는 중", Tone::Info),
        State::Sent => ("보냄", Tone::Good),
        State::Unsure => ("갔는지 모름", Tone::Warn),
        State::Failed => ("보내지 못함", Tone::Bad),
        State::Refused => ("보낼 권한이 없어 멈춤", Tone::Bad),
    };
    BadgeValue {
        text: text.to_string(),
        tone,
    }
}

fn shortened(body: String) -> String {
    match body.char_indices().nth(MAX_WORDS) {
        Some((end, _)) => format!(
            "{}…\n\n(길어서 앞부분만 보입니다.)",
            body.get(..end).unwrap_or_default()
        ),
        None => body,
    }
}

fn words(entry: &LogEntry) -> String {
    if entry.kind == "created" && entry.body.is_empty() {
        return "문서를 만들었습니다.".to_string();
    }
    if entry.kind == "rule" {
        let (name, did) = entry.body.split_once('\n').unwrap_or((&entry.body, ""));
        return format!("자동화 '{name}': {did}");
    }
    if entry.kind == "extra" {
        let names: Vec<&str> = entry.changes.iter().map(|it| it.label.as_str()).collect();
        return match names.is_empty() {
            true => "지금은 없는 항목을 바꿨습니다.".to_string(),
            false => format!("더한 항목을 바꿨습니다: {}", names.join(", ")),
        };
    }
    entry.body.clone()
}

/// Adds a note and sends the entries again. It doesn't touch a form that is being edited.
pub fn post(_ask: &Ask, tx: &mut Tx, reply: &mut Reply, place: &FormPlace, text: &str) -> Res<()> {
    let id = place
        .id
        .ok_or_else(|| Error::Invalid("저장한 뒤에 메모를 남기십시오.".to_string()))?;
    must_see(tx, &place.model, id)?;
    if !tx.may_see_history(&place.model)? {
        return Err(Error::Invalid(
            "이 문서에는 메모를 남길 수 없습니다.".to_string(),
        ));
    }
    let text = typed::lines(text::trim(text))?;
    if text.is_empty() {
        return Err(Error::Invalid("메모를 입력하십시오.".to_string()));
    }
    tx.post(&place.model, id, &text)?;
    let entries = entries(tx, &place.model, id)?;
    reply.set(&self::place(), &entries);
    Ok(())
}

/// What a person says about an answer that may not be from whom it says.
pub fn decide(
    tx: &mut Tx,
    reply: &mut Reply,
    place: &FormPlace,
    entry: &str,
    how: Decide,
) -> Res<()> {
    let (id, message) = numbers(place, entry)?;
    must_see(tx, &place.model, id)?;
    tx.decide_reply(&place.model, id, message, how)?;
    let entries = entries(tx, &place.model, id)?;
    reply.set(&self::place(), &entries);
    Ok(())
}

/// The ids of the document and of the message.
fn numbers(place: &FormPlace, entry: &str) -> Res<(i64, i64)> {
    let message = entry.strip_prefix(MESSAGE).and_then(|it| it.parse().ok());
    place
        .id
        .zip(message)
        .ok_or_else(|| Error::Invalid("없는 메시지입니다.".to_string()))
}

/// What a person says about a letter of which nobody knows whether it went.
pub fn settle(
    tx: &mut Tx,
    reply: &mut Reply,
    place: &FormPlace,
    entry: &str,
    how: Settle,
) -> Res<()> {
    let (id, message) = numbers(place, entry)?;
    must_see(tx, &place.model, id)?;
    tx.settle_message(&place.model, id, message, how)?;
    let entries = entries(tx, &place.model, id)?;
    reply.set(&self::place(), &entries);
    Ok(())
}

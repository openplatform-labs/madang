//! The history of a record and the notes of its users.

use crate::a2ui::{At, Change, EntryKind, TimelineEntry};
use crate::ask::Ask;
use crate::place::FormPlace;
use crate::reply::Reply;
use crate::screen::must_see;
use crate::typed;
use mbase::{Error, Res, text};
use mkernel::{LogEntry, Tx};

/// Older entries stay in the database.
const MAX_ENTRIES: usize = 200;

/// Where the entries are in `main`.
pub fn place() -> At<Vec<TimelineEntry>> {
    At::new("/log")
}

/// The latest entry first.
pub fn entries(tx: &mut Tx, model: &str, id: i64) -> Res<Vec<TimelineEntry>> {
    let zone = tx.zone();
    let found = tx.latest_history(model, id, MAX_ENTRIES)?;
    Ok(found
        .into_iter()
        .map(|entry| TimelineEntry {
            id: entry.id.to_string(),
            at: entry.at.map(|at| at.korean_in(zone)).unwrap_or_default(),
            kind: match entry.kind.as_str() {
                "note" => EntryKind::Note,
                "changed" => EntryKind::Change,
                _ => EntryKind::System,
            },
            text: words(&entry),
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
        })
        .collect())
}

fn words(entry: &LogEntry) -> String {
    if entry.kind == "created" && entry.body.is_empty() {
        return "문서를 만들었습니다.".to_string();
    }
    entry.body.clone()
}

/// Adds a note and sends the entries again. It doesn't touch a form that is being edited.
pub fn post(_ask: &Ask, tx: &mut Tx, reply: &mut Reply, place: &FormPlace, text: &str) -> Res<()> {
    let id = place
        .id
        .ok_or_else(|| Error::Invalid("저장한 뒤에 메모를 남기십시오.".to_string()))?;
    must_see(tx, &place.model, id)?;
    if !tx.registry().model(&place.model)?.logged {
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

//! The dates of all elements of a project, from the first to the last.

use super::{FIXED, MODEL};
use crate::{element, job};
use mbase::{Date, Error, Res};
use mkernel::{Query, Tx, field};
use std::collections::BTreeMap;

/// When an element is worked on. Both days belong to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    pub dates: Option<(Date, Date)>,
    /// Its last day is over and it isn't finished. Then it ends today at the earliest.
    pub is_late: bool,
    /// Somebody has chosen a day at which those before it aren't finished.
    pub is_clash: bool,
}

/// One of the lowest elements, as it was planned and as it went.
struct Piece {
    days: i64,
    fixed: Option<Date>,
    begun: Option<Date>,
    finished: Option<Date>,
    /// The elements before it, with the days between.
    before: Vec<(i64, i64)>,
}

fn move_by(date: Date, days: i64) -> Res<Date> {
    date.add_days(i32::try_from(days).map_err(|_| Error::Overflow)?)
}

/// As it stands on this day. Runs without the rights of the user.
pub fn spans(tx: &mut Tx, job: i64, today: Date) -> Res<BTreeMap<i64, Span>> {
    tx.sudo(|tx| {
        let first = tx.date(job::MODEL, job, "date")?;
        let all = tx.links(job::MODEL, job, "element_ids")?;
        let mut open = BTreeMap::new();
        for id in &all {
            if tx.links(element::MODEL, *id, "child_ids")?.is_empty() {
                open.insert(*id, read(tx, *id)?);
            }
        }
        let mut found: BTreeMap<i64, Span> = BTreeMap::new();
        // Each round finishes those that wait for nothing any more. A circle would be left over, and is refused anyway.
        loop {
            let ready: Vec<i64> = open
                .iter()
                .filter(|(_, piece)| piece.before.iter().all(|(id, _)| !open.contains_key(id)))
                .map(|(id, _)| *id)
                .collect();
            if ready.is_empty() {
                break;
            }
            for id in ready {
                if let Some(piece) = open.remove(&id) {
                    let span = place(&piece, &found, first, today)?;
                    found.insert(id, span);
                }
            }
        }
        for id in all {
            cover(tx, id, &mut found)?;
        }
        Ok(found)
    })
}

fn read(tx: &mut Tx, id: i64) -> Res<Piece> {
    let mut before = Vec::new();
    for link in tx.search(MODEL, field("after_id").eq(id))? {
        if let Some(other) = tx.link(MODEL, link, "before_id")? {
            before.push((other, tx.int(MODEL, link, "lag")?));
        }
    }
    Ok(Piece {
        days: tx.int(element::MODEL, id, "days")?,
        fixed: tx.date(element::MODEL, id, FIXED)?,
        begun: tx.date(element::MODEL, id, "begun_on")?,
        finished: tx.date(element::MODEL, id, "finished_on")?,
        before,
    })
}

fn place(
    piece: &Piece,
    found: &BTreeMap<i64, Span>,
    first: Option<Date>,
    today: Date,
) -> Res<Span> {
    // The day after the last of those before it. Those without dates say nothing.
    let mut after: Option<Date> = None;
    for (id, lag) in &piece.before {
        if let Some((_, last)) = found.get(id).and_then(|span| span.dates) {
            after = after.max(Some(move_by(last, lag.saturating_add(1))?));
        }
    }
    let is_clash = piece.finished.is_none()
        && piece
            .fixed
            .zip(after)
            .is_some_and(|(fixed, after)| fixed < after);
    let Some(mut start) = piece.fixed.or(after).or(first).filter(|_| piece.days > 0) else {
        return Ok(Span::default());
    };
    // What has begun doesn't begin again later.
    if let Some(begun) = piece.begun.filter(|_| piece.fixed.is_none()) {
        start = start.min(begun);
    }
    let last = move_by(start, piece.days.saturating_sub(1))?;
    if let Some(finished) = piece.finished {
        return Ok(Span {
            dates: Some((start.min(finished), finished)),
            is_late: false,
            is_clash,
        });
    }
    Ok(Span {
        dates: Some((start, last.max(today))),
        is_late: last < today,
        is_clash,
    })
}

/// An element with others below it lasts from the first of them to the last.
fn cover(tx: &mut Tx, id: i64, found: &mut BTreeMap<i64, Span>) -> Res<()> {
    if found.contains_key(&id) {
        return Ok(());
    }
    let below = field("id").child_of(id).and(field("is_leaf").eq(true));
    let below = Query::new(below).archived();
    let mut whole = Span::default();
    for own in tx.page(element::MODEL, &below)? {
        let Some(span) = found.get(&own) else {
            continue;
        };
        whole.is_late |= span.is_late;
        whole.dates = match (whole.dates, span.dates) {
            (Some((first, last)), Some((start, end))) => Some((first.min(start), last.max(end))),
            (one, other) => one.or(other),
        };
    }
    found.insert(id, whole);
    Ok(())
}

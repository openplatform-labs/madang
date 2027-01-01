//! The data of a schedule: a line for each record, with its days in numbers and in words.

use super::board::cards::texts;
use super::days;
use crate::a2ui::{GanttData, GanttRow, Mode, Tone};
use crate::ask::Ask;
use crate::list::table::marks;
use crate::spot::spot;
use crate::views::{GanttView, ListView};
use mbase::{Date, Error, Res};
use mkernel::{Domain, Kind, Tx, Value};
use std::collections::BTreeSet;

pub struct Shown {
    pub data: GanttData,
    pub note: Option<String>,
}

/// `chosen` has made sure that the user may see both dates. Whatever else is hidden from the user is left out.
pub fn shown(
    ask: &Ask,
    tx: &mut Tx,
    view: &ListView,
    gantt: &GanttView,
    matches: &Domain,
) -> Res<Shown> {
    let (ids, note) = days::first(tx, view, &gantt.sort, matches)?;
    let known: BTreeSet<i64> = ids.iter().copied().collect();
    let tones = marks(tx, view, &ids)?;
    let gantt = seen(tx, view, gantt)?;
    let mut notes = texts(ask, tx, view, &gantt.note, &ids)?.into_iter();
    let can_move = days::can_move(tx, view, Mode::Gantt)?;
    let today = tx.today();
    let (mut from, mut until) = (today, today);
    let mut rows = Vec::new();
    for id in &ids {
        let mut row = row(tx, view, &gantt, *id, &known)?;
        row.tone = tones.get(id).copied().filter(|tone| *tone != Tone::Neutral);
        if let Some((start, end)) = days_of(tx, view, &gantt, *id)? {
            (from, until) = (from.min(start), until.max(end));
        }
        row.note = notes.next().unwrap_or_default();
        row.locked = can_move && !days::may_write(ask, tx, view, *id)?;
        rows.push(row);
    }
    Ok(Shown {
        data: GanttData {
            from: from.to_string(),
            until: until.to_string(),
            today: today.to_string(),
            rows,
            start_label: label(tx, view, &gantt.start)?,
            end_label: label(tx, view, &gantt.end)?,
        },
        note,
    })
}

pub fn label(tx: &Tx, view: &ListView, path: &str) -> Res<String> {
    Ok(spot(tx.registry(), &view.model, path)?.field.label.clone())
}

/// Without what the user may not see.
fn seen(tx: &mut Tx, view: &ListView, gantt: &GanttView) -> Res<GanttView> {
    let mut seen = gantt.clone();
    for path in [
        &mut seen.title,
        &mut seen.group,
        &mut seen.level,
        &mut seen.percent,
        &mut seen.sum,
        &mut seen.fixed,
    ] {
        if !path.is_empty() && !tx.may_see(&view.model, path)? {
            path.clear();
        }
    }
    let mut badges = Vec::new();
    for badge in seen.badges {
        if tx.may_see(&view.model, &badge)? {
            badges.push(badge);
        }
    }
    seen.badges = badges;
    if let Some((links, before)) = &gantt.after
        && !tx.may_see(&view.model, &format!("{links}.{before}"))?
    {
        seen.after = None;
    }
    Ok(seen)
}

/// What the bar covers.
fn days_of(tx: &mut Tx, view: &ListView, gantt: &GanttView, id: i64) -> Res<Option<(Date, Date)>> {
    let start = tx.date(&view.model, id, &gantt.start)?;
    let end = tx.date(&view.model, id, &gantt.end)?;
    let start_or_end = start.or(end);
    Ok(start_or_end
        .zip(end.or(start))
        .filter(|(start, end)| start <= end))
}

fn row(
    tx: &mut Tx,
    view: &ListView,
    gantt: &GanttView,
    id: i64,
    known: &BTreeSet<i64>,
) -> Res<GanttRow> {
    let model = view.model.as_str();
    let mut row = GanttRow {
        id: id.to_string(),
        label: words(tx, model, id, &gantt.title)?,
        group: words(tx, model, id, &gantt.group)?,
        sum: is_set(tx, model, id, &gantt.sum)?,
        fixed: is_set(tx, model, id, &gantt.fixed)?,
        ..GanttRow::default()
    };
    if row.label.is_empty() {
        row.label = tx.label(model, id)?;
    }
    if !gantt.level.is_empty() {
        let level = tx.int(model, id, &gantt.level)?.saturating_sub(1);
        row.depth = usize::try_from(level).ok().filter(|depth| *depth > 0);
    }
    let mut badges = Vec::new();
    for badge in &gantt.badges {
        if is_set(tx, model, id, badge)? {
            badges.push(spot(tx.registry(), model, badge)?.field.label.clone());
        }
    }
    row.badge = badges.join(", ");
    let mut text = Vec::new();
    let own = [
        tx.date(model, id, &gantt.start)?,
        tx.date(model, id, &gantt.end)?,
    ];
    let bar = days_of(tx, view, gantt, id)?;
    if let (Some(_), [Some(day), None] | [None, Some(day)]) = (bar, own) {
        let (place, path) = if own[1].is_some() {
            (&mut row.end, &gantt.end)
        } else {
            (&mut row.start, &gantt.start)
        };
        *place = day.to_string();
        text.push(format!("{} {day}", label(tx, view, path)?));
    } else if let Some((start, end)) = bar {
        row.start = start.to_string();
        row.end = end.to_string();
        let length = end.days_since(start).saturating_add(1);
        text.push(format!("{start} ~ {end}"));
        text.push(format!("{length}일"));
    } else {
        text.push("날짜 없음".to_string());
        row.fixed = false;
    }
    if !gantt.percent.is_empty() {
        let percent = tx.dec(model, id, &gantt.percent)?;
        row.percent = Some(percent);
        text.push(format!("{}%", percent.shown()));
    }
    row.text = text.join(" · ");
    if let Some((links, before)) = &gantt.after {
        row.after = after(tx, model, id, links, before, known)?;
    }
    Ok(row)
}

/// Those that are on the screen, too.
fn after(
    tx: &mut Tx,
    model: &str,
    id: i64,
    links: &str,
    before: &str,
    known: &BTreeSet<i64>,
) -> Res<Vec<String>> {
    let target = match &spot(tx.registry(), model, links)?.field.kind {
        Kind::Many { to, .. } => to.clone(),
        _ => return Ok(Vec::new()),
    };
    let mut found = Vec::new();
    for link in tx.links(model, id, links)? {
        if let Some(other) = tx.link(&target, link, before)?
            && known.contains(&other)
        {
            found.push(other.to_string());
        }
    }
    Ok(found)
}

fn words(tx: &mut Tx, model: &str, id: i64, path: &str) -> Res<String> {
    if path.is_empty() {
        return Ok(String::new());
    }
    match tx.get(model, id, path) {
        Ok(Value::Text(text)) => Ok(text),
        Ok(Value::Ref(_)) => tx.link_label(model, id, path),
        // A record behind the path that the user may not read has no name here.
        Ok(_) | Err(Error::Access(_)) => Ok(String::new()),
        Err(error) => Err(error),
    }
}

fn is_set(tx: &mut Tx, model: &str, id: i64, path: &str) -> Res<bool> {
    if path.is_empty() {
        return Ok(false);
    }
    let value = tx.get(model, id, path)?;
    Ok(!value.is_empty() && value != Value::Bool(false))
}

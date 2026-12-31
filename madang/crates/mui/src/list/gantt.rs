//! The data of a schedule: a line for each record, with its days in numbers and in words.

use super::paging;
use crate::a2ui::{GanttData, GanttRow, Tone};
use crate::list::table::marks;
use crate::spot::spot;
use crate::views::{GanttView, ListView};
use mbase::{Date, Error, Res};
use mkernel::{Domain, Kind, Query, Tx, Value};
use std::collections::BTreeSet;

/// More lines are no picture any more.
const MAX_ROWS: usize = 300;

pub struct Shown {
    pub data: GanttData,
    pub note: Option<String>,
}

/// `chosen` has made sure that the user may see both dates. Whatever else is hidden from the user is left out.
pub fn shown(tx: &mut Tx, view: &ListView, gantt: &GanttView, matches: &Domain) -> Res<Shown> {
    let order = paging::order(tx, view, "")?;
    let total = tx.count(&view.model, matches.clone())?;
    let first = Query::new(matches.clone()).order(&order).page(0, MAX_ROWS);
    let ids = tx.page(&view.model, &first)?;
    let known: BTreeSet<i64> = ids.iter().copied().collect();
    let tones = marks(tx, view, &ids)?;
    let gantt = seen(tx, view, gantt)?;
    let today = tx.today();
    let (mut from, mut until) = (today, today);
    let mut rows = Vec::new();
    for id in &ids {
        let mut row = row(tx, view, &gantt, *id, &known)?;
        row.tone = tones.get(id).copied().filter(|tone| *tone != Tone::Neutral);
        if let Some((start, end)) = days(tx, view, &gantt, *id)? {
            (from, until) = (from.min(start), until.max(end));
        }
        rows.push(row);
    }
    Ok(Shown {
        data: GanttData {
            from: from.to_string(),
            until: until.to_string(),
            today: today.to_string(),
            rows,
        },
        note: (total > ids.len())
            .then(|| format!("줄이 많아 처음 {MAX_ROWS}개만 보입니다. 조건으로 좁히십시오.")),
    })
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

fn days(tx: &mut Tx, view: &ListView, gantt: &GanttView, id: i64) -> Res<Option<(Date, Date)>> {
    let start = tx.date(&view.model, id, &gantt.start)?;
    let end = tx.date(&view.model, id, &gantt.end)?;
    Ok(start.zip(end).filter(|(start, end)| start <= end))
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
    if let Some((start, end)) = days(tx, view, gantt, id)? {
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

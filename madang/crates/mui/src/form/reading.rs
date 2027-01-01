//! A saved record, to read.

use super::cells::Names;
use super::look::{Look, is_internal, of_record};
use super::sheet::{Block, Entry, Sheet, Table};
use super::{extras, flow, header, lines, log, related};
use crate::a2ui::{
    At, Column, Crumb, Field, FieldKind, FlowStrip, Id, Line, LineColumn, LineItems, Section,
    Split, StageTrack, SurfaceId, TextLine, TextVariant, Timeline, TotalRow, Totals, Ui, token,
};
use crate::ask::Ask;
use crate::place::{FormPlace, Place};
use crate::reply::Page;
use crate::spot::Spot;
use crate::views::{FormView, TotalsRow};
use crate::{act, drafts, format, news, todo, views};
use mbase::Res;
use mkernel::{DraftLine, Kind, Tx};
use std::collections::BTreeMap;

pub fn page(ask: &Ask, tx: &mut Tx, view: &FormView, place: &FormPlace, id: i64) -> Res<Page> {
    let here = Place::Form(place.clone());
    let mut ui = Ui::new();
    let mut all = vec![header::of_record(ask, tx, &mut ui, view, place, id, false)?];
    all.extend(related::line(ask, tx, &mut ui, view, place, id)?);
    all.extend(header::warnings(ask, tx, &mut ui, view, place, id)?);
    if let Some((stages, current)) = header::track_ahead(tx, view, id)? {
        let current = ui.put(At::new("/stage"), current);
        let stages = ui.put(At::new("/stages"), stages);
        let mut line = StageTrack::new(stages, current);
        let offered = tx.actions(&view.model, id)?;
        let action = offered
            .iter()
            .find(|action| header::is_of_track(view, action));
        if let Some(action) = action {
            line = line.on_select(act::run(&here, &action.name));
        }
        all.push(ui.add("track", line));
    }
    let steps = flow::steps(ask, tx, view, id)?;
    if !steps.is_empty() {
        let steps = ui.put(At::new("/flow"), steps);
        all.push(ui.add("flow", FlowStrip::new(steps)));
    }
    let body = body(ask, tx, &mut ui, view, id)?;
    let has_history = tx.may_see_history(&view.model)?;
    let has_messages = tx.may_see_messages(&view.model)?;
    let mut side: Vec<Id> = todo::beside(ask, tx, &mut ui, place, id)?
        .into_iter()
        .chain(news::beside(ask, tx, &mut ui, place, id)?)
        .chain(drafts::beside(ask, tx, &mut ui, place, id)?)
        .collect();
    if has_history || has_messages {
        let entries = log::entries(tx, &view.model, id)?;
        let entries = ui.put(log::place(), entries);
        let mut timeline = Timeline::new(entries).title(match (has_history, has_messages) {
            (true, true) => "이력과 대화",
            (true, false) => "이력",
            _ => "대화",
        });
        if has_history {
            timeline = timeline.on_post(act::post(&here));
        }
        if has_messages && tx.may_send_messages(&view.model)? {
            timeline = timeline.on_settle(act::settle(&here));
        }
        side.push(ui.add("timeline", timeline));
    }
    if side.is_empty() {
        all.extend(body);
    } else {
        let main = ui.add("body", Column::new(body));
        let side = ui.add("side", Column::new(side));
        all.push(ui.add("split", Split::new(main, side)));
    }
    let list = header::home_list(ask, tx, place)?;
    Ok(Page {
        place: here,
        title: header::title(tx, view, id)?,
        active: list.map(|list| list.key.clone()).unwrap_or_default(),
        surface: ui.surface(SurfaceId::Main, Column::new(all)),
    })
}

fn body(ask: &Ask, tx: &mut Tx, ui: &mut Ui, view: &FormView, id: i64) -> Res<Vec<Id>> {
    let sheet = Sheet::new(tx, view)?;
    let mut look = of_record(tx, &sheet, id)?;
    look.opens = opens(ask, tx, &sheet)?;
    leave_out(tx, &sheet, id, &mut look)?;
    let title = header::title(tx, view, id)?;
    let told = header::told(tx, view, id)?;
    // The first section stands right below the title and doesn't say the same again, whatever field it is in.
    let mut is_first = true;
    let mut names = Names::default();
    let mut found = Vec::new();
    let mut empty = Vec::new();
    // Behind the first section, as while it is edited.
    let mut added = extras::reading(tx, ui, &view.model, id, &mut empty)?;
    for block in &sheet.blocks {
        match block {
            Block::Section(section, entries) => {
                let mut fields = Vec::new();
                for entry in entries {
                    let path = &entry.item.path;
                    // A notice says so if it is stored away, and else there is nothing to say.
                    if path == "active"
                        || told.contains(path)
                        || look.hidden.contains(path)
                        || is_first && format::text(tx, &view.model, id, path)? == title
                    {
                        continue;
                    }
                    match field(ask, tx, ui, view, entry, id)? {
                        Some(field) => fields.push(field),
                        None => empty.push(entry.label().to_string()),
                    }
                }
                is_first = false;
                if !fields.is_empty() {
                    found.push(framed(ui, section, fields, &look));
                }
                found.extend(added.take());
            }
            Block::Table(lines) if look.closed_tables.contains(&lines.view.field) => {}
            Block::Table(lines) => {
                let (mut rows, drafts) = lines::saved(tx, &mut names, &view.model, id, lines)?;
                let columns = columns(ask, tx, view, lines, &drafts, id)?;
                let mut columns = lines::telling(lines, &look, columns, &rows, true);
                lines::lead(&mut columns, &mut rows);
                let is_internal = is_internal(tx, &view.model, id, &lines.view.internal_when)?;
                found.push(table(ui, lines, columns, rows, is_internal));
            }
            Block::Totals(sums, _) if look.closed_tables.contains(&sums.id) => {}
            Block::Totals(sums, rows) => {
                found.push(totals(tx, ui, view, &sums.id, rows, id)?);
            }
        }
    }
    found.extend(added);
    if !empty.is_empty() {
        let text = format!("비어 있는 항목: {}", empty.join(", "));
        let line = TextLine::new(text.as_str()).variant(TextVariant::Caption);
        let line = ui.add("empty", line);
        found.push(ui.add("empty_frame", Section::new(vec![line]).screen_only(true)));
    }
    Ok(found)
}

/// Where the names in the tables lead to, by the field of the table and the column.
fn opens(ask: &Ask, tx: &mut Tx, sheet: &Sheet) -> Res<BTreeMap<(String, String), String>> {
    let mut found = BTreeMap::new();
    for block in &sheet.blocks {
        let Block::Table(table) = block else {
            continue;
        };
        for column in table.columns.iter().filter(|it| it.view.is_linked) {
            let to = match &column.at.field.kind {
                Kind::One { to } => to.as_str(),
                // What the line is called leads to the line itself.
                Kind::Text => table.model,
                _ => continue,
            };
            let place = (table.view.field.clone(), column.view.path.clone());
            found.insert(place, header::form_of(ask, tx, to)?);
        }
    }
    Ok(found)
}

/// The columns that are there to be filled in and say nothing afterwards.
fn leave_out(tx: &mut Tx, sheet: &Sheet, id: i64, look: &mut Look) -> Res<()> {
    let model = sheet.view.model.as_str();
    for block in &sheet.blocks {
        let Block::Table(table) = block else {
            continue;
        };
        for column in &table.columns {
            if !tx.sudo(|tx| tx.matches(model, id, &column.view.when_read))? {
                let place = (table.view.field.clone(), column.view.path.clone());
                look.closed_columns.insert(place);
            }
        }
    }
    Ok(())
}

pub fn framed(ui: &mut Ui, section: &views::Section, children: Vec<Id>, look: &Look) -> Id {
    let has_page = section.items.iter().any(|item| item.is_page);
    let mut frame = Section::new(children)
        .columns(if has_page { 1usize } else { 2 })
        .screen_only(look.internal_sections.contains(&section.id));
    if !section.title.is_empty() {
        frame = frame.title(section.title.as_str());
    }
    if !section.note.is_empty() {
        frame = frame.note(section.note.as_str());
    }
    ui.add(&section_name(&section.id), frame)
}

pub fn section_name(id: &str) -> String {
    format!("section_{id}")
}

/// `None` if it is empty. One line below everything names those, so that they take no room and still nobody has to guess
/// what could be filled in.
fn field(
    ask: &Ask,
    tx: &mut Tx,
    ui: &mut Ui,
    view: &FormView,
    entry: &Entry,
    id: i64,
) -> Res<Option<Id>> {
    let path = entry.item.path.as_str();
    let model = view.model.as_str();
    let place = |group: &str| format!("/{group}/{}", token(path));
    let mut field = Field::new(entry.label())
        .wide(entry.item.is_wide)
        .screen_only(entry.item.is_internal);
    match entry.at.field.kind {
        Kind::Choice(_) if ask.views.is_state(entry.at) => {
            let Some(badge) = format::badge(ask.views, tx, model, id, path)? else {
                return Ok(None);
            };
            field = field.tags(ui.put(At::new(&place("tags")), vec![badge]));
            return Ok(Some(ui.add(path, field)));
        }
        Kind::Links { .. } | Kind::Many { .. } => {
            let records = records(ask, tx, model, id, path)?;
            if records.is_empty() {
                return Ok(None);
            }
            field = field.records(ui.put(At::new(&place("records")), records));
            return Ok(Some(ui.add(path, field)));
        }
        _ => {}
    }
    if entry.item.is_page {
        let text = tx.text(model, id, path)?;
        return Ok(ui.embed(path, &text));
    }
    // A box without its tick is as empty as an input without a word.
    let is_unticked = entry.at.field.kind == Kind::Bool && !tx.flag(model, id, path)?;
    let mut text = if entry.item.hides_zero {
        format::text_unless_zero(tx, model, id, path)?
    } else {
        format::text(tx, model, id, path)?
    };
    if text.is_empty() || is_unticked {
        return Ok(None);
    }
    text.push_str(&entry.item.suffix);
    field = field.value(ui.put(At::new(&place("shown")), text));
    field = field.kind(field_kind(entry.at));
    let link = header::link(ask, tx, model, id, path)?;
    if !link.is_empty() {
        field = field.location(ui.put(At::<String>::new(&place("links")), link));
    }
    Ok(Some(ui.add(path, field)))
}

/// The names behind an x2many, each with the way to its form if there is one.
fn records(ask: &Ask, tx: &mut Tx, model: &str, id: i64, path: &str) -> Res<Vec<Crumb>> {
    let (to, linked) = format::behind(tx, model, id, path)?;
    let mut found = Vec::new();
    for id in linked {
        found.push(Crumb {
            label: tx.label(&to, id)?,
            location: header::location(ask, tx, &to, id)?,
        });
    }
    Ok(found)
}

pub fn field_kind(at: Spot<'_>) -> FieldKind {
    match &at.field.kind {
        Kind::LongText => FieldKind::Multiline,
        kind if kind.is_number() => FieldKind::Number,
        _ => FieldKind::Text,
    }
}

fn columns(
    ask: &Ask,
    tx: &mut Tx,
    view: &FormView,
    table: &Table,
    lines: &[DraftLine],
    id: i64,
) -> Res<Vec<LineColumn>> {
    let currency = match &view.amount {
        Some((_, path)) if tx.may_see(&view.model, path)? => {
            format::currency(tx, &view.model, id, path)?
        }
        _ => None,
    };
    lines::columns(tx, ask.views, &view.model, table, lines, currency)
}

fn table(
    ui: &mut Ui,
    table: &Table,
    columns: Vec<LineColumn>,
    rows: Vec<Line>,
    is_internal: bool,
) -> Id {
    let field = table.view.field.as_str();
    let rows = ui.put(At::new(&format!("/lines/{}", token(field))), rows);
    let mut items = LineItems::new(columns, rows, table.title_field().to_string()).readonly(true);
    if !table.view.empty.is_empty() {
        items = items.empty_text(table.view.empty.as_str());
    }
    let items = ui.add(field, items);
    titled(ui, table, items, is_internal)
}

/// The component has no title of its own.
pub fn titled(ui: &mut Ui, table: &Table, items: Id, is_internal: bool) -> Id {
    ui.add(
        &table_name(table),
        Section::new(vec![items])
            .title(table.label())
            .screen_only(is_internal)
            .columns(1usize),
    )
}

/// Of the frame around the table.
pub fn table_name(table: &Table) -> String {
    format!("{}_frame", table.view.field)
}

fn totals(
    tx: &mut Tx,
    ui: &mut Ui,
    view: &FormView,
    name: &str,
    rows: &[(&TotalsRow, Spot<'_>)],
    id: i64,
) -> Res<Id> {
    let mut found = Vec::new();
    for (row, _) in rows {
        if !tx.sudo(|tx| tx.matches(&view.model, id, &row.when))? {
            continue;
        }
        found.push(TotalRow {
            label: row.label.clone(),
            value: format::text(tx, &view.model, id, &row.path)?,
            kind: row.kind,
        });
    }
    let rows = ui.put(sums_at(name), found);
    Ok(ui.add(name, Totals::new(rows)))
}

/// Where the sums with this name are.
pub fn sums_at(name: &str) -> At<Vec<TotalRow>> {
    match name {
        "totals" => At::new("/sums"),
        _ => At::new(&format!("/sums_{name}")),
    }
}

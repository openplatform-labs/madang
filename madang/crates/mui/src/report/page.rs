//! The screen of a report.

use super::{Answered, table};
use crate::a2ui::{
    At, Chart, Column, DataTable, Notice, PageHeader, PeriodBar, Section, SelectOption, SurfaceId,
    TableRow, Tone, Ui,
};
use crate::answers::{Asker, edited, inputs};
use crate::place::{Place, ReportPlace, write_pairs};
use crate::reply::{Page, Reply};
use crate::views::{Report, Shortcut, Shortcuts};
use crate::{act, format, paths};
use mbase::Res;
use mkernel::Tx;

/// The name under which the shape of the table comes back together with the answers. No param can have it.
const SHAPE: &str = "#shape";
/// The browser would draw more for seconds, and nobody reads them.
const MAX_ROWS: usize = 1_000;

fn note_at() -> At<String> {
    At::new("/note")
}

fn empty_at() -> At<String> {
    At::new("/empty")
}

/// What the empty table says. Until the user has said what the report needs, no other condition would help.
fn empty_text(answered: &Answered) -> String {
    let missing = answered
        .view
        .params
        .iter()
        .find(|param| param.is_required && answered.read.vals.value(&param.name).is_empty());
    match missing {
        Some(param) => format!("위에서 '{}'부터 정해 주십시오.", param.label),
        None => "보여 줄 내용이 없습니다. 조건을 바꿔 보십시오.".to_string(),
    }
}

/// Whether the table on the screen can show this answer. Without a report, it stays as it is.
pub fn fits(answered: &Answered, shown: &ReportPlace) -> bool {
    match &answered.report {
        Some(report) => shape(report) == shown.param(SHAPE),
        None => true,
    }
}

/// What the components depend on, unlike their data.
fn shape(report: &Report) -> String {
    let columns: Vec<String> = report
        .columns
        .iter()
        .map(|column| format!("{:?} {:?}", column.kind, column.label))
        .collect();
    let chart = report.chart.as_ref();
    let chart = chart.map(|chart| format!("{:?} {:?}", chart.kind, chart.title));
    format!(
        "{} {} {}",
        columns.join(","),
        opens_something(report),
        chart.unwrap_or_default()
    )
}

fn opens_something(report: &Report) -> bool {
    report.rows.iter().any(|row| row.is_open())
}

/// The line under the title: what the report is, what its function says about the figures, and what is missing.
fn note(tx: &mut Tx, answered: &Answered) -> Res<String> {
    let mut parts = vec![answered.view.note.clone()];
    if let Some(report) = &answered.report {
        parts.push(report.note.clone());
        if report.rows.len() > MAX_ROWS {
            parts.push(format!("줄이 많아 처음 {MAX_ROWS}개만 보입니다."));
        }
        if report.chart.is_some() && report.rows.len() > table::MAX_CATEGORIES {
            let shown = table::MAX_CATEGORIES;
            parts.push(format!("차트에는 처음 {shown}개만 보입니다."));
        }
        if let Some(currency) = table::unit(report) {
            parts.push(format!("단위:\u{a0}{}", format::unit(tx, currency)?));
        }
    }
    parts.retain(|part| !part.is_empty());
    Ok(parts.join(" · "))
}

/// The buttons for whole periods and the like. Wrong answers have none, since nothing follows from them.
fn shortcuts(tx: &mut Tx, answered: &Answered) -> Res<Shortcuts> {
    match answered.view.shortcuts {
        Some(find) if answered.read.errors.0.is_empty() => find(tx, &answered.read.vals),
        _ => Ok(Shortcuts::default()),
    }
}

fn choices_at() -> At<Vec<SelectOption>> {
    At::new("/shortcuts/choices")
}

fn chosen_at() -> At<String> {
    At::new("/shortcuts/chosen")
}

fn step_at(way: &str) -> At<SelectOption> {
    At::new(&format!("/shortcuts/{way}"))
}

fn as_option(shortcut: &Shortcut) -> SelectOption {
    SelectOption {
        value: write_pairs(&shortcut.answers),
        label: shortcut.label.clone(),
        tone: None,
    }
}

/// The values of `PeriodBar` with their places.
struct Bar {
    choices: Vec<SelectOption>,
    /// The choice that the answers are now. Empty if they are none of them.
    chosen: String,
    before: SelectOption,
    after: SelectOption,
}

impl Bar {
    fn of(tx: &mut Tx, answered: &Answered) -> Res<Bar> {
        let found = shortcuts(tx, answered)?;
        let vals = &answered.read.vals;
        let is_now = |shortcut: &&Shortcut| {
            let mut answers = shortcut.answers.iter();
            answers.all(|(name, answer)| edited(&vals.value(name)) == *answer)
        };
        let chosen = found.choices.iter().find(is_now);
        let step = |way: &Option<Shortcut>| way.as_ref().map(as_option).unwrap_or_default();
        Ok(Bar {
            chosen: chosen.map(|it| as_option(it).value).unwrap_or_default(),
            choices: found.choices.iter().map(as_option).collect(),
            before: step(&found.before),
            after: step(&found.after),
        })
    }
}

/// The answers that a shortcut has changed go to their inputs.
pub fn put_answers(reply: &mut Reply, answered: &Answered, answers: &[(String, String)]) {
    for (name, _) in answers {
        let value = answered.read.vals.value(name);
        reply.set(&paths::answer::<String>(name), &edited(&value));
    }
}

fn rows(tx: &mut Tx, report: &Report) -> Res<Vec<TableRow>> {
    table::rows(tx, report, MAX_ROWS)
}

pub fn show(tx: &mut Tx, reply: &mut Reply, answered: &Answered) -> Res<()> {
    let view = answered.view;
    let place = Place::Report(answered.place.clone());
    let event = act::query(&Place::report(&view.key));
    let mut ui = Ui::new();
    let mut parts = Vec::new();
    let note = note(tx, answered)?;
    let note = ui.put(note_at(), note);
    parts.push(ui.add("header", PageHeader::new(view.title.as_str()).note(note)));
    if !view.params.is_empty() {
        let asker = Asker::Report(&view.key);
        let vals = &answered.read.vals;
        let fields = inputs(&mut ui, tx, asker, &view.params, vals, Some(&event))?;
        parts.push(ui.add("answers", Section::new(fields).columns(4usize)));
    }
    if view.shortcuts.is_some() {
        let bar = Bar::of(tx, answered)?;
        let bar = PeriodBar::new(ui.put(choices_at(), bar.choices), event.clone())
            .value(ui.put(chosen_at(), bar.chosen))
            .before(ui.put(step_at("before"), bar.before))
            .after(ui.put(step_at("after"), bar.after));
        parts.push(ui.add("shortcuts", bar));
    }
    ui.put(paths::errors(), answered.read.errors.clone());
    let problem = ui.put(paths::notice(), answered.problem.clone());
    let notice = Notice::new(problem).tone(Tone::Warn.as_str());
    parts.push(ui.add("notice", notice));
    if let Some(report) = &answered.report {
        ui.put(paths::answer::<String>(SHAPE), shape(report));
        if let (Some(chart), Some(data)) = (&report.chart, table::chart(tx, report)?) {
            let at = ui.put(paths::chart(), data);
            parts.push(ui.add("chart", Chart::new(chart.kind, chart.title.as_str(), at)));
        }
        let mut table = DataTable::new(table::columns(report))
            .rows(ui.put(paths::rows(), rows(tx, report)?))
            .totals(ui.put(paths::totals(), table::totals(tx, report)?))
            .empty_text(ui.put(empty_at(), empty_text(answered)));
        if opens_something(report) {
            table = table.on_open(act::row(&Place::report(&view.key)));
        }
        parts.push(ui.add("table", table));
    }
    reply.page(Page {
        place,
        title: view.title.clone(),
        active: view.key.clone(),
        surface: ui.surface(SurfaceId::Main, Column::new(parts)),
    });
    Ok(())
}

pub fn update(tx: &mut Tx, reply: &mut Reply, answered: &Answered) -> Res<()> {
    reply.form_errors(answered.read.errors.clone(), &answered.problem);
    if answered.view.shortcuts.is_some() {
        let bar = Bar::of(tx, answered)?;
        reply.set(&choices_at(), &bar.choices);
        reply.set(&chosen_at(), &bar.chosen);
        reply.set(&step_at("before"), &bar.before);
        reply.set(&step_at("after"), &bar.after);
    }
    let Some(report) = &answered.report else {
        return Ok(());
    };
    reply.set(&note_at(), &note(tx, answered)?);
    reply.set(&empty_at(), &empty_text(answered));
    reply.set(&paths::rows(), &rows(tx, report)?);
    reply.set(&paths::totals(), &table::totals(tx, report)?);
    if let Some(data) = table::chart(tx, report)? {
        reply.set(&paths::chart(), &data);
    }
    let place = Place::Report(answered.place.clone());
    reply.set_shell(&paths::location(), &place.location());
    Ok(())
}

//! A form with its inputs.

use super::cells::{self, Names};
use super::change::{Where, Wrong};
use super::condition::holds;
use super::draft::Filled;
use super::look::{self, Look};
use super::reading::{field_kind, framed, section_name, sums_at, table_name, titled};
use super::sheet::{Block, Entry, Table};
use super::wire::malformed;
use super::{header, lines};
use crate::a2ui::{
    ActionBar, ActionButton, At, Column, Field, Id, InputField, InputKind, Line, LineCell,
    LineItems, Named, Notice, PageHeader, RecordPicker, Ref, SelectOption, SurfaceId, TotalRow,
    Totals, Ui, Variant, Wire, assign, token,
};
use crate::ask::Ask;
use crate::format;
use crate::place::{FormPlace, Place};
use crate::reply::Page;
use crate::source::Source;
use crate::spot::{Spot, spot};
use crate::views::{NEW, Views};
use crate::{act, paths};
use mbase::crypto::{sha256, to_hex};
use mbase::{Json, Res};
use mkernel::{Kind, Tx, Value};

/// The page with the state of the form in it. It sends its data model with each request.
pub fn page(
    ask: &Ask,
    tx: &mut Tx,
    place: &FormPlace,
    filled: &mut Filled,
    notice: &str,
    is_dirty: bool,
) -> Res<Page> {
    let here = Place::Form(place.clone());
    let look = look::of_form(tx, filled)?;
    let mut ui = Ui::new();
    let (head, title) = head(ask, tx, &mut ui, place, filled, &look)?;
    let mut all = vec![head, header::notice(&mut ui, notice)];
    let mut form = Form {
        views: ask.views,
        here: &here,
        filled,
        look: &look,
        names: Names::default(),
        shown: Vec::new(),
    };
    let before = all.len();
    for block in &form.filled.sheet.blocks {
        all.push(match block {
            Block::Section(section, entries) => {
                let mut children = Vec::new();
                for entry in entries {
                    children.push(form.entry(tx, &mut ui, entry)?);
                }
                if look.closed_sections.contains(&section.id) {
                    hidden(&mut ui, &section_name(&section.id), children)
                } else {
                    framed(&mut ui, section, children, &look)
                }
            }
            Block::Table(table) => form.table(tx, &mut ui, table)?,
            Block::Totals(totals, _) if look.closed_tables.contains(&totals.id) => {
                hidden(&mut ui, &totals.id, Vec::new())
            }
            Block::Totals(totals, rows) => {
                let mut found = Vec::new();
                for (row, at) in rows {
                    let model = form.filled.sheet.view.model.as_str();
                    if !holds(tx, model, &row.when, &form.filled.values)? {
                        continue;
                    }
                    found.push(TotalRow {
                        label: row.label.clone(),
                        value: form.text(tx, *at, &row.path)?,
                        kind: row.kind,
                    });
                }
                let rows = ui.put(sums_at(&totals.id), found);
                ui.add(&totals.id, Totals::new(rows))
            }
        });
    }
    // Behind the first section, before what is long.
    let extras = &form.filled.extras;
    let extras = extras.inputs(&mut ui, &here, &form.filled.wrong, &mut form.shown);
    let is_led = matches!(form.filled.sheet.blocks.first(), Some(Block::Section(..)));
    let behind = before.saturating_add(usize::from(is_led));
    if let Some(extras) = extras {
        all.insert(behind.min(all.len()), extras);
    }
    let shown = Json::Obj(form.shown);
    all.push(bar(&mut ui, &here, place.id.is_none()));
    ui.put(paths::errors(), errors(&filled.wrong));
    ui.put(paths::dirty(), is_dirty);
    let mut surface = ui.surface(SurfaceId::Main, Column::new(all)).sends_data();
    let components = Json::Arr(surface.components.clone()).to_string();
    let entries = filled.sheet.entries().into_iter();
    let files: Vec<String> = entries
        .filter(|entry| entry.is_input && entry.item.input == Some(InputKind::File))
        .map(|entry| entry.item.path.clone())
        .collect();
    let state = &mut filled.kept;
    state.look = to_hex(&sha256(components.as_bytes()));
    state.shown = shown;
    let closed = look.hidden.iter().chain(&look.readonly);
    state.closed = closed.chain(&look.closed_tables).cloned().collect();
    assign(
        &mut surface.data,
        paths::form_state().path(),
        state.without_files(&files).sealed(tx)?,
    );
    let list = header::home_list(ask, tx, place)?;
    Ok(Page {
        place: here.clone(),
        title,
        active: list.map(|list| list.key.clone()).unwrap_or_default(),
        surface,
    })
}

/// The header, and the title of the browser tab.
fn head(
    ask: &Ask,
    tx: &mut Tx,
    ui: &mut Ui,
    place: &FormPlace,
    filled: &Filled,
    look: &Look,
) -> Res<(Id, String)> {
    let view = filled.sheet.view;
    if let Some(id) = place.id {
        let head = header::of_record(ask, tx, ui, view, place, id, true)?;
        return Ok((head, header::title(tx, view, id)?));
    }
    let model = tx.registry().model(&view.model)?;
    // What the user still chooses on this very form is no name for it.
    let is_asked = filled.sheet.entry(&view.kind).is_some() && !look.hidden.contains(&view.kind);
    let kind = match filled.values.get(&view.kind) {
        Some(value) if !is_asked => {
            let at = spot(tx.registry(), &view.model, &view.kind)?;
            format::plain(tx, at.field, value)
        }
        _ => String::new(),
    };
    // The button of the list has said what this will be.
    let button = ask.views.list(&place.list).ok();
    let button = button.and_then(|list| list.new_button.clone());
    let button = button.filter(|label| label != NEW);
    let title = match button {
        Some(label) if kind.is_empty() => label,
        _ if kind.is_empty() => format!("새 {}", model.label),
        _ => format!("새 {kind}"),
    };
    let mut head = PageHeader::new(ui.put(At::new("/title"), title.clone()));
    if let Some(crumbs) = header::crumbs(ask, tx, ui, place)? {
        head = head.crumbs(crumbs);
    }
    Ok((ui.add("header", head), title))
}

fn bar(ui: &mut Ui, here: &Place, is_new: bool) -> Id {
    let back = if is_new { "취소" } else { "되돌리기" };
    let back = ui.add("discard", ActionButton::new(back, act::discard(here)));
    let save = ActionButton::new("저장", act::save(here)).variant(Variant::Primary);
    let save = ui.add("save", save);
    let bar = ActionBar::new(vec![back, save]).text("저장해야 반영됩니다.");
    ui.add("bar", bar)
}

/// Keeps the place of something that a condition hides, so that it can come back while somebody is typing: a component
/// can be exchanged by its id, and a notice without words takes no room.
fn hidden(ui: &mut Ui, name: &str, children: Vec<Id>) -> Id {
    ui.add(name, Notice::new("").actions(children))
}

/// The errors by the names of their inputs. Those of cells are in the lines.
fn errors(wrong: &[Wrong]) -> Named<String> {
    let mut found: Vec<(String, String)> = Vec::new();
    for error in wrong {
        if let Where::Field(name) | Where::Table(name) = &error.at
            && !found.iter().any(|(known, _)| known == name)
        {
            found.push((name.clone(), error.text.clone()));
        }
    }
    Named(found)
}

struct Form<'f, 'r> {
    views: &'f Views,
    here: &'f Place,
    filled: &'f Filled<'r>,
    look: &'f Look,
    names: Names,
    /// What is at `/draft`, without inputs that can't be used.
    shown: Vec<(String, Json)>,
}

impl Form<'_, '_> {
    fn entry(&mut self, tx: &mut Tx, ui: &mut Ui, entry: &Entry) -> Res<Id> {
        let item = entry.item;
        let path = item.path.as_str();
        let is_hidden = self.look.hidden.contains(path);
        if !entry.is_input {
            return if is_hidden {
                Ok(hidden(ui, path, Vec::new()))
            } else {
                self.value(tx, ui, entry)
            };
        }
        let cell = self.input(tx, ui, entry)?;
        if is_hidden {
            return Ok(hidden(ui, path, Vec::new()));
        }
        let at = |group: &str| At::<bool>::new(&format!("/look/{group}/{}", token(path)));
        let required = ui.put(at("required"), self.look.required.contains(path));
        let readonly = ui.put(at("readonly"), self.look.readonly.contains(path));
        let event = act::change(self.here, path);
        let help = entry.at.field.help.as_str();
        if matches!(cell, LineCell::Record(_) | LineCell::Records(_)) {
            let source = Source::Field {
                model: self.filled.sheet.view.model.clone(),
                field: path.to_string(),
                column: None,
            };
            let source = source.text();
            let mut picker = match cell {
                LineCell::Records(_) => {
                    let at = paths::draft::<Vec<Ref>>(path);
                    RecordPicker::new(entry.label(), source, at).multiple(true)
                }
                _ => RecordPicker::new(entry.label(), source, paths::draft::<Ref>(path)),
            };
            if !item.placeholder.is_empty() {
                picker = picker.placeholder(item.placeholder.as_str());
            }
            if !help.is_empty() {
                picker = picker.help(help);
            }
            let picker = picker
                .required(required)
                .readonly(readonly)
                .error(paths::error(path))
                .wide(item.is_wide)
                .on_change(event);
            return Ok(ui.add(path, picker));
        }
        let mut input = match cell {
            LineCell::Check(_) => InputField::new(entry.label(), paths::draft::<bool>(path)),
            _ => InputField::new(entry.label(), paths::draft::<String>(path)),
        };
        let kind = input_kind(entry);
        input = input
            .kind(kind)
            .wide(item.is_wide || kind == InputKind::Multiline);
        input = match &entry.at.field.kind {
            Kind::Int => input.digits(0usize),
            Kind::Dec { digits } => input.digits(*digits),
            Kind::Money { .. } => {
                let currency = self.currency(tx, path)?;
                input.digits(lines::money_digits(tx, entry.at, currency)?)
            }
            Kind::Choice(_) => {
                let at = At::new(&format!("/options/{}", token(path)));
                let options: Vec<SelectOption> = lines::select_options(entry.at);
                input.options(ui.put(at, options))
            }
            _ => input,
        };
        if !item.placeholder.is_empty() {
            input = input.placeholder(item.placeholder.as_str());
        }
        if !item.suffix.is_empty() {
            input = input.suffix(item.suffix.as_str());
        }
        if !help.is_empty() {
            input = input.help(help);
        }
        let input = input
            .required(required)
            .readonly(readonly)
            .error(paths::error(path))
            .on_change(event);
        Ok(ui.add(path, input))
    }

    /// Puts the value of an input into the data model, or what was typed if it can't be used.
    fn input(&mut self, tx: &mut Tx, ui: &mut Ui, entry: &Entry) -> Res<LineCell> {
        let path = entry.item.path.as_str();
        let value = self.filled.values.get(path).unwrap_or(&Value::Null);
        let cell = cells::write(tx, &mut self.names, entry.at.field, value)?;
        self.shown.push((path.to_string(), cell.json()));
        let is_here = |wrong: &&Wrong| matches!(&wrong.at, Where::Field(name) if name == path);
        let mut wrong = self.filled.wrong.iter().filter(is_here);
        let typed = wrong.find_map(|wrong| wrong.typed.clone());
        ui.put(paths::draft::<Json>(path), typed.unwrap_or(cell.json()));
        Ok(cell)
    }

    /// A field that nobody edits here, with the value of the draft.
    fn value(&mut self, tx: &mut Tx, ui: &mut Ui, entry: &Entry) -> Res<Id> {
        let path = entry.item.path.as_str();
        let mut field = Field::new(entry.label()).wide(entry.item.is_wide);
        if entry.at.field.kind.is_x2many() {
            let names = self.titles(tx, entry.at, path)?.join(", ");
            let at = At::new(&format!("/shown/{}", token(path)));
            let names = ui.put(at, names);
            return Ok(ui.add(path, field.value(names)));
        }
        let mut text = self.text(tx, entry.at, path)?;
        if !text.is_empty() {
            text.push_str(&entry.item.suffix);
        }
        let at = At::new(&format!("/shown/{}", token(path)));
        field = field.value(ui.put(at, text)).kind(field_kind(entry.at));
        Ok(ui.add(path, field))
    }

    fn titles(&mut self, tx: &mut Tx, at: Spot<'_>, path: &str) -> Res<Vec<String>> {
        let model = crate::spot::target(at.field)?;
        let mut titles = Vec::new();
        if let Some(value) = self.filled.values.get(path) {
            for id in value.ids() {
                titles.push(self.names.of(tx, model, *id)?.label);
            }
        }
        Ok(titles)
    }

    /// A value of the draft as people read it.
    fn text(&mut self, tx: &mut Tx, at: Spot<'_>, path: &str) -> Res<String> {
        if at.field.kind.is_relation() {
            return Ok(self.titles(tx, at, path)?.join(", "));
        }
        let value = self.filled.values.get(path).unwrap_or(&Value::Null);
        match (&at.field.kind, value) {
            (Kind::Money { .. }, Value::Dec(amount)) => {
                let currency = self.currency(tx, path)?;
                format::amount_of(tx, at, *amount, currency)
            }
            _ => Ok(format::plain(tx, at.field, value)),
        }
    }

    fn currency(&self, tx: &Tx, path: &str) -> Res<Option<i64>> {
        let model = self.filled.sheet.view.model.as_str();
        let path = tx.registry().currency_path(model, path)?;
        let currency = path.and_then(|path| self.filled.values.get(&path));
        Ok(currency.and_then(|currency| currency.as_ref_id()))
    }

    /// The currency of the document, for a table without lines.
    fn main_currency(&self, tx: &Tx) -> Res<Option<i64>> {
        for block in &self.filled.sheet.blocks {
            let paths: Vec<&str> = match block {
                Block::Totals(_, rows) => rows.iter().map(|(row, _)| row.path.as_str()).collect(),
                Block::Section(_, entries) => entries
                    .iter()
                    .map(|entry| entry.item.path.as_str())
                    .collect(),
                Block::Table(_) => Vec::new(),
            };
            for path in paths {
                if let Some(currency) = self.currency(tx, path)? {
                    return Ok(Some(currency));
                }
            }
        }
        Ok(None)
    }

    fn table(&mut self, tx: &mut Tx, ui: &mut Ui, table: &Table) -> Res<Id> {
        let field = table.view.field.as_str();
        let model = self.filled.sheet.view.model.as_str();
        let none = Vec::new();
        let drafts = self.filled.lines.get(field).unwrap_or(&none);
        let currency = self.main_currency(tx)?;
        let columns = lines::columns(tx, self.views, model, table, drafts, currency)?;
        let state = self.filled.kept.known_table(field);
        let state = state.ok_or_else(malformed)?;
        let mut rows = lines::edited(tx, &mut self.names, table, state, drafts)?;
        let columns = lines::telling(table, self.look, columns, &rows, false);
        let at: At<Vec<Line>> = if table.is_input {
            self.shown.push((field.to_string(), rows.json()));
            paths::draft(field)
        } else {
            At::new(&format!("/lines/{}", token(field)))
        };
        lines::mark(&mut rows, field, &self.filled.wrong);
        let rows = ui.put(at, rows);
        let mut items = LineItems::new(columns, rows, table.title_field().to_string())
            .error(paths::error(field));
        if table.is_input {
            items = items
                .can_add(table.can_add)
                .can_remove(table.can_remove)
                .can_reorder(table.can_move)
                .sections(table.can_add && table.sections().is_some())
                .on_change(act::change_lines(self.here, field));
        } else {
            items = items.readonly(true);
        }
        if table.can_add {
            items = items.new_line(cells::named(&state.blank));
        }
        if !table.view.empty.is_empty() {
            items = items.empty_text(table.view.empty.as_str());
        }
        let items = ui.add(field, items);
        Ok(if self.look.closed_tables.contains(field) {
            hidden(ui, &table_name(table), vec![items])
        } else {
            titled(ui, table, items, false)
        })
    }
}

/// What the view says, or else what fits the field.
fn input_kind(entry: &Entry) -> InputKind {
    entry.item.input.unwrap_or(match &entry.at.field.kind {
        Kind::Int | Kind::Dec { .. } => InputKind::Number,
        Kind::Money { .. } => InputKind::Money,
        Kind::Date => InputKind::Date,
        Kind::DateTime => InputKind::DateTime,
        Kind::Choice(_) => InputKind::Select,
        Kind::Bool => InputKind::Check,
        Kind::LongText => InputKind::Multiline,
        _ => InputKind::Text,
    })
}

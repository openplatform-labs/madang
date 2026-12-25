//! A form as one user gets it: the view without what they may not see, and what they could edit at all. Conditions such
//! as `Item::when` come on top of it, see `look`.

use super::condition::paths_of;
use crate::list::in_one_of;
use crate::spot::{Spot, spot, target};
use crate::views::{
    FormView, Item, LineField, Lines, Part, Section, SectionLines, Totals, TotalsRow,
};
use mbase::Res;
use mkernel::{Access, FieldDef, Kind, Registry, Tx};
use std::collections::BTreeSet;

#[derive(Debug, Clone)]
pub struct Sheet<'r> {
    pub view: &'r FormView,
    pub blocks: Vec<Block<'r>>,
}

#[derive(Debug, Clone)]
pub enum Block<'r> {
    Section(&'r Section, Vec<Entry<'r>>),
    Table(Table<'r>),
    Totals(&'r Totals, Vec<(&'r TotalsRow, Spot<'r>)>),
}

/// A field in a section.
#[derive(Debug, Clone, Copy)]
pub struct Entry<'r> {
    pub item: &'r Item,
    pub at: Spot<'r>,
    pub is_input: bool,
}

/// The lines of an x2many.
#[derive(Debug, Clone)]
pub struct Table<'r> {
    pub view: &'r Lines,
    pub field: &'r FieldDef,
    /// The model of the lines.
    pub model: &'r str,
    pub columns: Vec<Column<'r>>,
    pub is_input: bool,
    /// Whether lines that are saved can be edited.
    pub can_change: bool,
    pub can_add: bool,
    pub can_remove: bool,
    pub can_move: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Column<'r> {
    pub view: &'r LineField,
    pub at: Spot<'r>,
    pub is_input: bool,
}

/// The paths to ask the kernel for.
#[derive(Debug, Clone, Default)]
pub struct Paths {
    pub seen: BTreeSet<String>,
    /// Those that only conditions need and the user may not see.
    pub unseen: BTreeSet<String>,
}

impl<'r> Sheet<'r> {
    pub fn new<'a: 'r>(tx: &mut Tx<'a>, view: &'r FormView) -> Res<Sheet<'r>> {
        let mut blocks = Vec::new();
        for part in &view.parts {
            match part {
                Part::Section(section) => {
                    if !in_one_of(tx, &section.groups)? {
                        continue;
                    }
                    let entries = entries(tx, view, section)?;
                    // A section without items is a hint, such as what comes after saving.
                    if !entries.is_empty() || section.items.is_empty() {
                        blocks.push(Block::Section(section, entries));
                    }
                }
                Part::Lines(lines) => {
                    if let Some(table) = table(tx, view, lines)? {
                        blocks.push(Block::Table(table));
                    }
                }
                Part::Totals(totals) => {
                    let mut rows = Vec::new();
                    for row in &totals.rows {
                        if tx.may_see(&view.model, &row.path)? {
                            rows.push((row, spot(tx.registry(), &view.model, &row.path)?));
                        }
                    }
                    if !rows.is_empty() {
                        blocks.push(Block::Totals(totals, rows));
                    }
                }
            }
        }
        Ok(Sheet { view, blocks })
    }

    pub fn entries(&self) -> Vec<&Entry<'r>> {
        let mut found = Vec::new();
        for block in &self.blocks {
            if let Block::Section(_, entries) = block {
                found.extend(entries);
            }
        }
        found
    }

    pub fn tables(&self) -> Vec<&Table<'r>> {
        let mut found = Vec::new();
        for block in &self.blocks {
            if let Block::Table(table) = block {
                found.push(table);
            }
        }
        found
    }

    /// The input with this name at `paths::draft`.
    pub fn entry(&self, path: &str) -> Option<&Entry<'r>> {
        self.entries()
            .into_iter()
            .find(|entry| entry.is_input && entry.item.path == path)
    }

    pub fn table(&self, field: &str) -> Option<&Table<'r>> {
        self.tables()
            .into_iter()
            .find(|table| table.is_input && table.view.field == field)
    }

    /// Everything that the page and its conditions need.
    pub fn paths(&self, tx: &mut Tx) -> Res<Paths> {
        let model = self.view.model.as_str();
        let mut all = BTreeSet::new();
        if !self.view.kind.is_empty() {
            all.insert(self.view.kind.clone());
        }
        for block in &self.blocks {
            match block {
                Block::Section(section, entries) => {
                    all.extend(paths_of(&section.when));
                    for entry in entries {
                        let item = entry.item;
                        all.insert(item.path.clone());
                        all.extend(tx.registry().currency_path(model, &item.path)?);
                        for condition in [&item.when, &item.readonly_when, &item.required_when] {
                            all.extend(paths_of(condition));
                        }
                    }
                }
                Block::Table(table) => {
                    all.extend(paths_of(&table.view.when));
                    for column in &table.columns {
                        all.extend(paths_of(&column.view.when));
                    }
                    let field = &table.view.field;
                    let paths = table.paths(tx.registry())?;
                    all.extend(paths.iter().map(|path| format!("{field}.{path}")));
                }
                Block::Totals(totals, rows) => {
                    all.extend(paths_of(&totals.when));
                    for (row, _) in rows {
                        all.extend(paths_of(&row.when));
                        all.insert(row.path.clone());
                        all.extend(tx.registry().currency_path(model, &row.path)?);
                    }
                }
            }
        }
        let mut paths = Paths::default();
        for path in all {
            if tx.may_see(model, &path)? {
                paths.seen.insert(path);
            } else {
                paths.unseen.insert(path);
            }
        }
        Ok(paths)
    }
}

impl Entry<'_> {
    pub fn label(&self) -> &str {
        if self.item.label.is_empty() {
            &self.at.field.label
        } else {
            &self.item.label
        }
    }
}

impl Column<'_> {
    pub fn label(&self) -> &str {
        if self.view.label.is_empty() {
            &self.at.field.label
        } else {
            &self.view.label
        }
    }
}

impl<'r> Table<'r> {
    pub fn column(&self, path: &str) -> Option<&Column<'r>> {
        self.columns.iter().find(|column| column.view.path == path)
    }

    pub fn label(&self) -> &str {
        if self.view.title.is_empty() {
            &self.field.label
        } else {
            &self.view.title
        }
    }

    /// The paths in a line that its cells and conditions need.
    pub fn paths(&self, registry: &Registry) -> Res<BTreeSet<String>> {
        let mut all: BTreeSet<String> = paths_of(&self.view.fixed_when).into_iter().collect();
        for column in &self.columns {
            all.insert(column.view.path.clone());
            all.extend(registry.currency_path(self.model, &column.view.path)?);
            all.extend(paths_of(&column.view.readonly_when));
        }
        if let Some(sections) = &self.view.sections {
            all.insert(sections.kind.clone());
            all.insert(sections.text.clone());
        }
        if !self.view.sequence.is_empty() {
            all.insert(self.view.sequence.clone());
        }
        Ok(all)
    }

    /// Headings and notes, if the user sees the column with their words.
    pub fn sections(&self) -> Option<&'r SectionLines> {
        let sections = self.view.sections.as_ref()?;
        self.column(&sections.text).map(|_| sections)
    }

    /// The column that holds the words of a heading.
    pub fn title_field(&self) -> &str {
        match (self.sections(), self.columns.first()) {
            (Some(sections), _) => &sections.text,
            (None, Some(column)) => &column.view.path,
            (None, None) => "",
        }
    }
}

fn entries<'r, 'a: 'r>(
    tx: &mut Tx<'a>,
    view: &'r FormView,
    section: &'r Section,
) -> Res<Vec<Entry<'r>>> {
    let mut entries = Vec::new();
    for item in &section.items {
        if !in_one_of(tx, &item.groups)? || !tx.may_see(&view.model, &item.path)? {
            continue;
        }
        let at = spot(tx.registry(), &view.model, &item.path)?;
        let is_own = !item.path.contains('.') && !matches!(at.field.kind, Kind::Many { .. });
        entries.push(Entry {
            item,
            at,
            is_input: is_own && !at.field.readonly && !item.is_readonly,
        });
    }
    Ok(entries)
}

fn table<'r, 'a: 'r>(
    tx: &mut Tx<'a>,
    view: &'r FormView,
    lines: &'r Lines,
) -> Res<Option<Table<'r>>> {
    let field = spot(tx.registry(), &view.model, &lines.field)?.field;
    let model = target(field)?;
    let is_shown = in_one_of(tx, &lines.groups)?
        && tx.may_see(&view.model, &lines.field)?
        && tx.may(model, Access::Read)?;
    if !is_shown {
        return Ok(None);
    }
    let mut columns = Vec::new();
    for column in &lines.columns {
        if !in_one_of(tx, &column.groups)? || !tx.may_see(model, &column.path)? {
            continue;
        }
        let at = spot(tx.registry(), model, &column.path)?;
        let is_own = !column.path.contains('.') && !matches!(at.field.kind, Kind::Many { .. });
        columns.push(Column {
            view: column,
            at,
            is_input: is_own && !at.field.readonly && !column.is_readonly,
        });
    }
    if columns.is_empty() {
        return Ok(None);
    }
    let is_input = !field.readonly && !lines.is_readonly;
    // To take a record off a many2many isn't to delete it.
    let is_link = matches!(field.kind, Kind::Links { .. });
    let can_move = !lines.sequence.is_empty()
        && !spot(tx.registry(), model, &lines.sequence)?.field.readonly
        && tx.may_see(model, &lines.sequence)?;
    let can_change = is_input && tx.may(model, Access::Update)?;
    Ok(Some(Table {
        view: lines,
        field,
        model,
        columns,
        is_input,
        can_change,
        can_add: is_input && lines.can_add && tx.may(model, Access::Create)?,
        can_remove: is_input && lines.can_remove && (is_link || tx.may(model, Access::Delete)?),
        can_move: can_change && can_move,
    }))
}

//! A form that isn't saved yet.

use super::cells::{self, Names};
use super::change::{self, Changes, Did, Step, Where, Wrong};
use super::condition::Values;
use super::extras::Extras;
use super::kept::Kept;
use super::sheet::{Paths, Sheet, Table};
use super::wire::malformed;
use crate::a2ui::{Named, Wire};
use crate::ask::Ask;
use crate::place::FormPlace;
use crate::views::FormView;
use mbase::{Error, Json, Res};
use mkernel::{Cmd, Draft, DraftLine, Input, Tx, Vals, Value};
use std::collections::BTreeMap;

/// If a request has more changes than this and one of them fails, all fail together. The browser sends one or two.
const MAX_SINGLE_STEPS: usize = 40;

/// A form with everything that the user has put in.
#[derive(Debug, Clone)]
pub struct Filled<'r> {
    pub sheet: Sheet<'r>,
    pub kept: Kept,
    /// By path. Those that only conditions need are among them, also if the user may not see them.
    pub values: Values,
    /// The lines by the field, in the order in which the user has them.
    pub lines: BTreeMap<String, Vec<DraftLine>>,
    /// What the company has added to such documents.
    pub extras: Extras,
    /// Inputs that can't be used, such as "12a" for a number.
    pub wrong: Vec<Wrong>,
    /// The labels of what the browser has changed but the user can't. It is put back.
    pub refused: Vec<String>,
    /// What the handlers have to say.
    pub notices: Vec<String>,
}

/// A form as it opens: the record, or the defaults of the kernel and `defaults` for a new one.
pub fn opened<'r, 'a: 'r>(
    tx: &mut Tx<'a>,
    view: &'r FormView,
    place: &FormPlace,
    defaults: Vals,
) -> Res<Filled<'r>> {
    let seen = match place.id {
        Some(id) => tx.int(&view.model, id, "write_seq")?,
        None => 0,
    };
    let sheet = Sheet::new(tx, view)?;
    let mut kept = Kept::new(&view.model, place.id, seen)?;
    for table in sheet.tables().into_iter().filter(|table| table.can_add) {
        kept.table(&table.view.field)?.blank = blank_line(tx, table)?;
    }
    let paths = sheet.paths(tx)?;
    let want: Vec<&str> = paths.seen.iter().map(|path| path.as_str()).collect();
    let draft = tx.draft(&view.model, place.id, Vals::new(), defaults, &want)?;
    let mut form = finish(tx, sheet, kept, paths, draft, Changes::default())?;
    form.extras = Extras::saved(tx, &view.model, place.id)?;
    Ok(form)
}

/// The form of this request, from `ask.main`. The kernel computes everything again. `also` are further fields of the
/// record or of its lines that are needed, as paths.
pub fn filled<'r, 'a: 'r>(
    ask: &Ask,
    tx: &mut Tx<'a>,
    view: &'r FormView,
    kept: Kept,
    also: &[String],
) -> Res<Filled<'r>> {
    let mut kept = kept;
    if let Some(id) = kept.id {
        tx.check_seen(&view.model, id, kept.seen)?;
        must_be_open(tx, view, id)?;
    }
    let sheet = Sheet::new(tx, view)?;
    let sent = ask.main.get("draft").ok_or_else(malformed)?;
    kept.take_files(sent);
    let mut changes = change::read(tx, &sheet, &mut kept, sent)?;
    let mut paths = sheet.paths(tx)?;
    for path in also {
        if !paths.seen.contains(path) {
            paths.unseen.insert(path.clone());
        }
    }
    let draft = computed(tx, &kept, &paths, &mut changes)?;
    let extras = Extras::sent(tx, &view.model, kept.id, sent, &mut changes)?;
    let mut form = finish(tx, sheet, kept, paths, draft, changes)?;
    form.extras = extras;
    Ok(form)
}

/// Nobody edits a record that `FormView::locked_when` locks.
pub fn must_be_open(tx: &mut Tx, view: &FormView, id: i64) -> Res<()> {
    if is_locked(tx, view, id)? {
        return Err(Error::Invalid(
            "지금 상태에서는 고칠 수 없습니다.".to_string(),
        ));
    }
    Ok(())
}

pub fn is_locked(tx: &mut Tx, view: &FormView, id: i64) -> Res<bool> {
    tx.sudo(|tx| tx.matches(&view.model, id, &view.locked_when))
}

/// Whether the user can do something about an error, so it belongs on the form.
pub fn is_users(error: &Error) -> bool {
    matches!(
        error,
        Error::Invalid(_) | Error::Access(_) | Error::NotFound(_) | Error::Overflow
    )
}

impl Filled<'_> {
    pub fn is_fine(&self) -> bool {
        self.wrong.is_empty() && self.refused.is_empty()
    }
}

fn computed(tx: &mut Tx, kept: &Kept, paths: &Paths, changes: &mut Changes) -> Res<Draft> {
    let want: Vec<&str> = paths.seen.iter().map(|path| path.as_str()).collect();
    let mut run = |edits: Vals, steps: &[&Step]| {
        let change = change::vals(steps, kept)?;
        tx.draft(&kept.model, kept.id, edits, change, &want)
    };
    let steps: Vec<&Step> = changes.steps.iter().collect();
    let mut draft = match run(kept.edits.clone(), &steps) {
        Ok(draft) => draft,
        Err(error) if !is_users(&error) || steps.is_empty() => return Err(error),
        Err(error) if steps.len() > MAX_SINGLE_STEPS => return Err(error),
        Err(_) => {
            // Find out which of them it is. The new lines come first, since the others count on them.
            let (added, rest): (Vec<&Step>, Vec<&Step>) = steps
                .iter()
                .copied()
                .partition(|step| matches!(step.what, Did::Add(_)));
            let mut draft = run(kept.edits.clone(), &added)?;
            for step in rest {
                match run(draft.edits.clone(), &[step]) {
                    Ok(next) => draft = with_notices(next, draft.notices),
                    Err(error) if is_users(&error) => changes.wrong.push(Wrong {
                        at: step.at.clone(),
                        text: error.user_message(),
                        typed: matches!(step.what, Did::Set(_)).then(|| step.typed.clone()),
                    }),
                    Err(error) => return Err(error),
                }
            }
            return Ok(draft);
        }
    };
    // A handler that reacts to one input may write another. What the user has typed at the same time comes first.
    let typed: Vec<&Step> = steps
        .iter()
        .copied()
        .filter(|step| matches!(step.what, Did::Set(_)))
        .collect();
    if typed.len() > 1 {
        let lost: Vec<&Step> = typed
            .into_iter()
            .filter(|step| !is_kept(kept, &draft, step))
            .collect();
        if !lost.is_empty() {
            let next = run(draft.edits.clone(), &lost)?;
            draft = with_notices(next, draft.notices);
        }
    }
    Ok(draft)
}

fn with_notices(draft: Draft, earlier: Vec<String>) -> Draft {
    let mut draft = draft;
    let mut notices = earlier;
    notices.append(&mut draft.notices);
    draft.notices = notices;
    draft
}

/// Whether the draft still has what the user has typed.
fn is_kept(kept: &Kept, draft: &Draft, step: &Step) -> bool {
    let Did::Set(wanted) = &step.what else {
        return true;
    };
    let found = match &step.at {
        Where::Field(path) => draft.values.get(path),
        Where::Cell { table, row, cell } => {
            let number = kept.known_table(table).and_then(|kept| kept.number(row));
            draft
                .lines
                .get(table)
                .and_then(|lines| lines.iter().find(|line| Some(line.id) == number))
                .and_then(|line| line.values.get(cell))
        }
        Where::Table(_) => None,
    };
    found.is_none_or(|found| found == wanted || (wanted.is_empty() && found.is_empty()))
}

fn finish<'r>(
    tx: &mut Tx,
    sheet: Sheet<'r>,
    kept: Kept,
    paths: Paths,
    draft: Draft,
    changes: Changes,
) -> Res<Filled<'r>> {
    let mut kept = kept;
    let mut values = draft.values;
    let mut lines = draft.lines;
    if !paths.unseen.is_empty() {
        // Conditions are the program's own, so they may look at what the user can't see.
        let want: Vec<&str> = paths.unseen.iter().map(|path| path.as_str()).collect();
        let edits = draft.edits.clone();
        let more = tx.sudo(|tx| tx.draft(&kept.model, kept.id, edits, Vals::new(), &want))?;
        values.extend(more.values);
        for (field, more) in more.lines {
            for line in lines.entry(field).or_default() {
                if let Some(more) = more.iter().find(|more| more.id == line.id) {
                    line.values.extend(more.values.clone());
                }
            }
        }
    }
    for table in sheet.tables() {
        let field = table.view.field.as_str();
        let state = kept.table(field)?;
        state.count_in(count_new(&draft.edits, field));
        let mut found = lines.remove(field).unwrap_or_default();
        if let Some(rows) = changes.rows.get(field) {
            let place = |line: &DraftLine| {
                let row = state.row(line.id);
                rows.iter()
                    .position(|known| *known == row)
                    .unwrap_or(usize::MAX)
            };
            found.sort_by_cached_key(place);
        }
        let sequence = &table.view.sequence;
        state.order = found
            .iter()
            .map(|line| {
                let number = match line.values.get(sequence) {
                    Some(Value::Int(number)) => *number,
                    _ => 0,
                };
                (state.row(line.id), number)
            })
            .collect();
        lines.insert(field.to_string(), found);
    }
    kept.edits = draft.edits;
    Ok(Filled {
        sheet,
        kept,
        values,
        lines,
        extras: Extras::default(),
        wrong: changes.wrong,
        refused: changes.refused,
        notices: draft.notices,
    })
}

/// How many new lines the kernel counts in this field.
fn count_new(edits: &Vals, field: &str) -> usize {
    let Some(Input::Lines(commands)) = edits.get(field) else {
        return 0;
    };
    let is_new = |command: &&Cmd| matches!(command, Cmd::Create(_));
    commands.iter().filter(is_new).count()
}

/// The cells of a line that the user adds: the defaults of its model. If they can't be told without the document, the
/// cells are empty until the first answer.
fn blank_line(tx: &mut Tx, table: &Table) -> Res<Json> {
    let want: Vec<&str> = table
        .columns
        .iter()
        .map(|column| column.view.path.as_str())
        .collect();
    let draft = match tx.draft(table.model, None, Vals::new(), Vals::new(), &want) {
        Ok(draft) => draft,
        Err(error) if is_users(&error) => Draft::default(),
        Err(error) => return Err(error),
    };
    let mut names = Names::default();
    let mut cells = Vec::new();
    for column in &table.columns {
        let path = &column.view.path;
        let empty = column.at.field.kind.empty();
        let value = draft.values.get(path).unwrap_or(&empty);
        let cell = cells::write(tx, &mut names, column.at.field, value)?;
        cells.push((path.clone(), cell));
    }
    Ok(Named(cells).json())
}

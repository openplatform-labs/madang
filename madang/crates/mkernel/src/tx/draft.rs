//! What a form shows before it is saved. The changes are really made, computations and all, and then taken back.

use super::lines::{Drafted, handle};
use super::{Mode, Tx};
use crate::def::registry::{FieldDef, ModelDef, ModelNo};
use crate::def::rules::Access;
use crate::vals::{Cmd, Input, Vals};
use crate::value::Value;
use mbase::{Error, Res};
use std::collections::{BTreeMap, BTreeSet};

const MAX_DEPTH: usize = 8;
/// How often handlers may cause others, and how many may run for one change. Each new line that a handler adds calls its
/// own handlers.
const MAX_ROUNDS: usize = 50;
const MAX_HANDLERS: usize = 10_000;

/// The state of a form.
#[derive(Debug, Clone, Default)]
pub struct Draft {
    /// Everything that differs from the saved record. Give it to the next `draft`, and in the end to `save`.
    pub edits: Vals,
    /// The wanted fields by path.
    pub values: BTreeMap<String, Value>,
    /// The wanted fields of lines by the name of the x2many.
    pub lines: BTreeMap<String, Vec<DraftLine>>,
    /// The keys of `values` and `lines` that the last change made different.
    pub changed: Vec<String>,
    /// What the handlers want to tell the user.
    pub notices: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct DraftLine {
    /// The number to use in `Cmd::Update` and `Cmd::Delete`: the id, or a negative one for a line that isn't saved.
    pub id: i64,
    pub values: BTreeMap<String, Value>,
}

impl PartialEq for DraftLine {
    fn eq(&self, other: &DraftLine) -> bool {
        self.id == other.id && self.values.iter().eq(other.values.iter())
    }
}

/// The paths that a form asks for, those of lines apart.
struct Wanted {
    own: Vec<String>,
    lines: BTreeMap<String, Vec<String>>,
}

/// The model, the place of the handler in it, and the record.
type Handler = (ModelNo, usize, i64);

type Shown = (BTreeMap<String, Value>, BTreeMap<String, Vec<DraftLine>>);

impl<'a> Tx<'a> {
    /// Shows what a form looks like after a change. `id` is `None` for a new record, `edits` is what the last draft
    /// gave (empty at first), `change` is what the user has done since, and `want` has the paths to show, such as
    /// `partner_id` or `line_ids.subtotal`. Nothing is kept: no records, numbers or history.
    pub fn draft(
        &mut self,
        model: &str,
        id: Option<i64>,
        edits: Vals,
        change: Vals,
        want: &[&str],
    ) -> Res<Draft> {
        let model = self.reg.model(model)?;
        self.refuse_readonly(model, &edits, 0)?;
        self.refuse_readonly(model, &change, 0)?;
        let wanted = self.wanted(model, want)?;
        let savepoint = self.savepoint();
        self.work.notices.clear();
        let mode = std::mem::replace(&mut self.mode, Mode::Draft);
        let result = self.draft_in(model, id, edits, change, &wanted);
        self.rollback_to(savepoint)?;
        let result = result.and_then(|draft| {
            if self.strict {
                self.check_draft(model, id, &draft, &wanted)?;
            }
            Ok(draft)
        });
        self.mode = mode;
        result
    }

    /// The edits have to lead to what the form shows, since only they are saved. A handler that keeps a computed value
    /// has to write the value too, or it is gone with the next draft.
    fn check_draft(
        &mut self,
        model: &'a ModelDef,
        id: Option<i64>,
        draft: &Draft,
        wanted: &Wanted,
    ) -> Res<()> {
        let savepoint = self.savepoint();
        let again = self.draft_in(model, id, draft.edits.clone(), Vals::new(), wanted);
        self.rollback_to(savepoint)?;
        let again = again?;
        for (path, value) in &draft.values {
            if again.values.get(path) != Some(value) {
                return self.complain(&format!(
                    "a form of {} shows {path} otherwise than it will be saved",
                    model.name
                ));
            }
        }
        for (path, lines) in &draft.lines {
            if again.lines.get(path) != Some(lines) {
                return self.complain(&format!(
                    "a form of {} shows lines of {path} otherwise than they will be saved",
                    model.name
                ));
            }
        }
        Ok(())
    }

    fn draft_in(
        &mut self,
        model: &'a ModelDef,
        id: Option<i64>,
        edits: Vals,
        change: Vals,
        wanted: &Wanted,
    ) -> Res<Draft> {
        let is_first = id.is_none() && edits.is_empty();
        let id = match id {
            Some(id) => {
                self.check_records(model.no, &[id], Access::Update)?;
                self.op(|tx| tx.write_in(model, &[id], edits))?;
                id
            }
            None => self.op(|tx| tx.create_in(model, edits))?,
        };
        let before = self.show(model, id, wanted)?;
        // The handlers of a new form also run for the defaults.
        let mut earlier = BTreeSet::new();
        if !is_first {
            earlier = std::mem::take(&mut self.work.written);
            self.work.defaulted.clear();
        }
        self.op(|tx| tx.write_in(model, &[id], change))?;
        self.run_onchanges()?;
        self.work.written.extend(earlier);
        let (values, lines) = self.show(model, id, wanted)?;
        let mut changed = Vec::new();
        for (path, value) in &values {
            if before.0.get(path) != Some(value) {
                changed.push(path.clone());
            }
        }
        for (path, value) in &lines {
            if before.1.get(path) != Some(value) {
                changed.push(path.clone());
            }
        }
        Ok(Draft {
            edits: self.edits_of(model, id, None, 0)?,
            values,
            lines,
            changed,
            notices: std::mem::take(&mut self.work.notices),
        })
    }

    fn wanted(&self, model: &ModelDef, want: &[&str]) -> Res<Wanted> {
        let mut wanted = Wanted {
            own: Vec::new(),
            lines: BTreeMap::new(),
        };
        for path in want {
            self.reg.walk(model.no, path)?;
            if let Some((first, rest)) = path.split_once('.') {
                let def = self.reg.def(self.reg.named(model, first)?)?;
                if def.kind.is_x2many() {
                    let columns = wanted.lines.entry(first.to_string()).or_default();
                    columns.push(rest.to_string());
                    continue;
                }
            }
            wanted.own.push(path.to_string());
        }
        Ok(wanted)
    }

    fn show(&mut self, model: &ModelDef, id: i64, wanted: &Wanted) -> Res<Shown> {
        self.recompute()?;
        // The rules can't hold for what is only half filled in. The user is the one who typed it.
        self.access.records.insert((model.no, id));
        self.access
            .records
            .extend(self.work.created.iter().copied());
        let mut values = BTreeMap::new();
        for path in &wanted.own {
            let steps = self.visible_steps(model.no, path)?;
            values.insert(path.clone(), self.shown_value(&steps, id)?);
        }
        let mut lines = BTreeMap::new();
        for (name, columns) in &wanted.lines {
            let def = self.reg.def(self.reg.named(model, name)?)?;
            let target = self.reg.model_def(self.reg.target_of(def)?)?;
            self.check_field(def)?;
            let drafted = self.adopt_lines(def, id)?;
            let found = self.value_of(def, id)?;
            let mut rows = Vec::new();
            let found = self.in_order(target.no, found.ids())?;
            for line in self.readable(target.no, &found)? {
                if self.is_made_elsewhere(def, id, line)? {
                    continue;
                }
                let mut values = BTreeMap::new();
                for path in columns {
                    let steps = self.visible_steps(target.no, path)?;
                    values.insert(path.clone(), self.shown_value(&steps, line)?);
                }
                let place = drafted.new.iter().position(|new| *new == Some(line));
                rows.push(DraftLine {
                    id: place.map_or(line, handle),
                    values,
                });
            }
            lines.insert(name.clone(), rows);
        }
        Ok((values, lines))
    }

    /// Each handler once for each record, also for fields that another handler has written.
    fn run_onchanges(&mut self) -> Res<()> {
        let mut done: BTreeSet<Handler> = BTreeSet::new();
        for _ in 0..MAX_ROUNDS {
            let due = self.due_handlers(&mut done)?;
            if due.is_empty() {
                return Ok(());
            }
            if done.len() > MAX_HANDLERS {
                break;
            }
            for (model, place, id) in due {
                let handler = self.reg.model_def(model)?.onchanges.get(place);
                if let Some((_, run)) = handler
                    && self.has_row(model, id)?
                {
                    self.op(|tx| tx.sudo(|tx| run(tx, id)))?;
                }
            }
        }
        Err(Error::Bug(
            "the handlers of a form cause each other without end".to_string(),
        ))
    }

    /// The handlers of everything that was written, apart from those in `done`, where they are added.
    fn due_handlers(&self, done: &mut BTreeSet<Handler>) -> Res<Vec<Handler>> {
        let mut due = Vec::new();
        for (field, id) in self.work.written.iter().chain(&self.work.defaulted) {
            let model = self.reg.model_def(self.reg.def(*field)?.model)?;
            for (place, (fields, _)) in model.onchanges.iter().enumerate() {
                let handler = (model.no, place, *id);
                if fields.contains(field) && done.insert(handler) {
                    due.push(handler);
                }
            }
        }
        Ok(due)
    }

    /// The field and the record where a value really is.
    fn home_of(&mut self, def: &'a FieldDef, id: i64) -> Res<Option<(&'a FieldDef, i64)>> {
        let Some((last, way)) = def.path.split_last() else {
            return Ok(Some((def, id)));
        };
        let holder = self.follow(way, id)?;
        let last = self.reg.def(*last)?;
        Ok(holder.map(|holder| (last, holder)))
    }

    /// Finds new lines that a handler made without a command on the document, and counts them in.
    fn adopt_lines(&mut self, def: &'a FieldDef, id: i64) -> Res<Drafted> {
        let Some((home, holder)) = self.home_of(def, id)? else {
            return Ok(Drafted::default());
        };
        let target = self.reg.target_of(home)?;
        let current = self.value_of(home, holder)?;
        let is_new = |line: &i64| self.work.created.contains(&(target, *line));
        let (new, old): (Vec<i64>, Vec<i64>) = current.ids().iter().copied().partition(is_new);
        let key = (home.no, holder);
        let mut drafted = self.work.drafted.get(&key).cloned().unwrap_or(Drafted {
            before: old,
            new: Vec::new(),
        });
        for line in new {
            if !drafted.new.contains(&Some(line)) && !self.is_made_elsewhere(def, id, line)? {
                drafted.new.push(Some(line));
            }
        }
        if !drafted.new.is_empty() {
            self.work.drafted.insert(key, drafted.clone());
        }
        Ok(drafted)
    }

    /// Whether another list has this new line already, which may stand in several of them. Only one of them makes it
    /// again in the next draft, and until it is saved only that one shows it.
    fn is_made_elsewhere(&mut self, def: &'a FieldDef, id: i64, line: i64) -> Res<bool> {
        let Some((home, holder)) = self.home_of(def, id)? else {
            return Ok(false);
        };
        let target = self.reg.target_of(home)?;
        for (key, drafted) in &self.work.drafted {
            if *key != (home.no, holder)
                && drafted.new.contains(&Some(line))
                && self.reg.target_of(self.reg.def(key.0)?)? == target
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The values that lead from the saved record to this state: what the user and the handlers wrote, as it is now. The
    /// user brings them back, so what they could not have written themselves is left out.
    fn edits_of(
        &mut self,
        model: &ModelDef,
        id: i64,
        came_by: Option<&FieldDef>,
        depth: usize,
    ) -> Res<Vals> {
        if depth > MAX_DEPTH {
            return Err(Error::Invalid("줄 안의 줄이 너무 깊습니다.".to_string()));
        }
        let mut edits = Vals::new();
        // A line in two lists is changed or deleted by the first of them. The second one wouldn't find it any more.
        let mut told = BTreeSet::new();
        for field in &model.fields {
            let def = self.reg.def(*field)?;
            let is_back =
                came_by.is_some_and(|by| by.inverse == Some(def.no) || def.inverse == Some(by.no));
            // The record behind a delegate is made anew from the fields that it lends.
            let is_own = def.delegate && self.leads_to_new(def, id)?;
            if def.readonly && self.work.written.contains(&(def.no, id)) {
                self.complain(&format!(
                    "a handler of a form sets {}, which is read-only and won't be saved: compute it instead",
                    self.reg.full_name(def)
                ))?;
            }
            if !def.writable || def.readonly || is_back || is_own || self.check_field(def).is_err()
            {
                continue;
            }
            let Some((home, holder)) = self.home_of(def, id)? else {
                continue;
            };
            // Among the lines of what it points to, the record would find itself again and again.
            if let ([link, _], Some(back)) = (def.path.as_slice(), home.inverse)
                && *link == back
            {
                continue;
            }
            let key = (home.no, holder);
            if home.inverse.is_some() || self.work.drafted.contains_key(&key) {
                let commands = self.line_edits(home, holder, depth, &mut told)?;
                if !commands.is_empty() {
                    edits.put(&def.name, Input::Lines(commands));
                }
            } else if self.work.written.contains(&key) {
                let value = match (self.value_of(def, id)?, def.target) {
                    (Value::Refs(ids), Some(target)) => Value::Refs(self.readable(target, &ids)?),
                    (Value::Ref(id), Some(target)) if !self.may_read(target, id)? => continue,
                    (value, _) => value,
                };
                edits.put(&def.name, Input::Value(value));
            }
        }
        Ok(edits)
    }

    /// Where a line went that isn't on this document any more. To unlink it would delete it.
    fn moved_to(&mut self, def: &FieldDef, line: i64) -> Res<Option<(&'a FieldDef, i64)>> {
        let Some(back) = def.inverse else {
            return Ok(None);
        };
        let back = self.reg.def(back)?;
        let Some(now) = self.ready(back, line)?.as_ref_id() else {
            return Ok(None);
        };
        let is_new = self.work.created.contains(&(def.model, now));
        Ok((!is_new).then_some((back, now)))
    }

    fn leads_to_new(&mut self, def: &FieldDef, id: i64) -> Res<bool> {
        let target = self.reg.target_of(def)?;
        let value = self.value_of(def, id)?;
        Ok(value
            .ids()
            .iter()
            .any(|it| self.work.created.contains(&(target, *it))))
    }

    fn has_written(&mut self, def: &FieldDef, id: i64, target: &ModelDef) -> Res<bool> {
        let lines = self.value_of(def, id)?;
        for (field, line) in &self.work.written {
            if self.reg.def(*field)?.model == target.no && lines.ids().contains(line) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// `told` are the saved lines that other lists of the same record have commands for.
    fn line_edits(
        &mut self,
        def: &'a FieldDef,
        id: i64,
        depth: usize,
        told: &mut BTreeSet<(ModelNo, i64)>,
    ) -> Res<Vec<Cmd>> {
        let target = self.reg.model_def(self.reg.target_of(def)?)?;
        let mut commands = Vec::new();
        // Without a command only a handler can have changed lines, and only those of the document itself.
        let is_known = self.work.drafted.contains_key(&(def.no, id));
        if !is_known && (depth > 0 || !self.has_written(def, id, target)?) {
            return Ok(commands);
        }
        let drafted = self.adopt_lines(def, id)?;
        let current = self.value_of(def, id)?;
        let below = depth.saturating_add(1);
        let mut dropped = Vec::new();
        for (place, line) in drafted.new.iter().enumerate() {
            // A line that was taken back keeps its number, since the user may still see the others with theirs.
            let vals = match line.filter(|line| current.ids().contains(line)) {
                Some(line) => self.edits_of(target, line, Some(def), below)?,
                None => {
                    dropped.push(Cmd::Delete(handle(place)));
                    Vals::new()
                }
            };
            commands.push(Cmd::Create(vals));
        }
        commands.extend(dropped);
        for line in &drafted.before {
            if current.ids().contains(line) {
                continue;
            }
            let is_gone = !self.has_row(target.no, *line)?;
            if is_gone && !told.insert((target.no, *line)) {
                continue;
            }
            commands.push(if is_gone {
                Cmd::Delete(*line)
            } else if let Some((back, now)) = self.moved_to(def, *line)? {
                let vals = self.edits_of(target, *line, Some(def), below)?;
                Cmd::Update(*line, vals.set(&back.name, now))
            } else {
                Cmd::Unlink(*line)
            });
        }
        for line in current.ids() {
            if drafted.new.contains(&Some(*line)) || self.is_made_elsewhere(def, id, *line)? {
                continue;
            }
            if !drafted.before.contains(line) {
                if !self.may_read(target.no, *line)? {
                    continue;
                }
                commands.push(Cmd::Link(*line));
            }
            let vals = self.edits_of(target, *line, Some(def), below)?;
            if !vals.is_empty() && told.insert((target.no, *line)) {
                commands.push(Cmd::Update(*line, vals));
            }
        }
        Ok(commands)
    }
}

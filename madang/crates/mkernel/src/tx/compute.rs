//! Keeps computed fields right. A change marks everything that depends on it, and a marked value is computed when it
//! is read or before the commit, whichever comes first.

use super::Tx;
use crate::def::registry::{Back, FieldDef, FieldNo, ModelNo, Run, Trigger};
use crate::value::Value;
use mbase::{Error, Res, platform};
use std::collections::{BTreeMap, BTreeSet};

/// Four computations on each level of the deepest tree. One takes about 9 kB of the stack without optimization.
const MAX_NESTING: usize = 128;
pub(super) const MAX_ROUNDS: usize = 100;

/// A computation that is running.
pub(super) struct Frame {
    compute: usize,
    /// The values that it was called for. It can't change others.
    asked: BTreeMap<FieldNo, BTreeSet<i64>>,
    /// What it assigned to fields that aren't stored.
    results: BTreeMap<(FieldNo, i64), Value>,
    /// Whether a stored value comes out of it in the end, so that reading an undeclared field would let it go stale.
    lasting: bool,
}

/// Computed values that were marked, and others with them.
#[derive(Debug, Clone)]
pub(super) struct Cause {
    field: FieldNo,
    /// Empty when all of them were computed.
    ids: Vec<i64>,
}

/// Computed values that someone is writing now. The write itself doesn't mark them.
pub(super) struct Shield {
    pub fields: Vec<FieldNo>,
    pub ids: BTreeSet<i64>,
}

impl Tx<'_> {
    /// Gives the result of a computation. Only for the function of a computed field, and only for its own fields.
    /// What it wasn't asked for stays as it is, so a value that the user just typed is safe.
    pub fn assign<V: Into<Value>>(
        &mut self,
        model: &str,
        id: i64,
        field: &str,
        value: V,
    ) -> Res<()> {
        let def = self.reg.field(model, field)?;
        let name = self.reg.full_name(def);
        let own = |frame: &Frame| def.compute == Some(frame.compute);
        let Some(frame) = self.frames.last().filter(|frame| own(frame)) else {
            return Err(Error::Bug(format!(
                "{name} is assigned outside of its computation"
            )));
        };
        if !is_asked(frame, def.no, id) {
            return Ok(());
        }
        let value = def
            .kind
            .accept(value.into())
            .map_err(|error| Error::Bug(format!("{name}: {error}")))?;
        let value = self.rounded(def, id, value)?;
        if def.stored {
            self.put(def, id, value)?;
        } else if let Some(frame) = self.frames.last_mut() {
            frame.results.insert((def.no, id), value);
        }
        Ok(())
    }

    /// Makes the values of a field ready to be read with `ready`.
    pub(super) fn ensure(&mut self, def: &FieldDef, ids: &[i64]) -> Res<()> {
        let Some(compute) = def.compute else {
            return Ok(());
        };
        let recursive = self.reg.compute_def(compute)?.recursive;
        if !def.stored {
            let mut missing = Vec::new();
            for id in ids {
                if !self.cache.contains_key(&(def.no, *id)) {
                    missing.push(*id);
                }
            }
            return self.compute_in_turn(compute, &missing, recursive);
        }
        let Some(todo) = self.work.todo.get(&def.no) else {
            return Ok(());
        };
        if !ids.iter().any(|id| todo.contains(id)) {
            return Ok(());
        }
        // One call for all that are due is quicker than one call for each.
        let due: Vec<i64> = if recursive {
            ids.iter().copied().filter(|id| todo.contains(id)).collect()
        } else {
            todo.iter().copied().collect()
        };
        self.compute_in_turn(compute, &due, recursive)
    }

    /// Records of a recursive field go one by one, since one of them may need another one's result.
    fn compute_in_turn(&mut self, compute: usize, ids: &[i64], recursive: bool) -> Res<()> {
        if ids.is_empty() {
            return Ok(());
        }
        if !recursive {
            return self.run_compute(compute, ids);
        }
        for id in ids {
            self.run_compute(compute, &[*id])?;
        }
        Ok(())
    }

    fn run_compute(&mut self, compute: usize, ids: &[i64]) -> Res<()> {
        let def = self.reg.compute_def(compute)?;
        if self.frames.len() >= MAX_NESTING {
            return Err(Error::Invalid(
                "계산이 너무 깊게 이어집니다. 상하 관계가 순환하지 않는지 확인하십시오."
                    .to_string(),
            ));
        }
        self.settle_doubts(&def.fields, ids)?;
        let mut asked: BTreeMap<FieldNo, BTreeSet<i64>> = BTreeMap::new();
        for field in &def.fields {
            let mine = asked.entry(*field).or_default();
            for id in ids {
                let due = if def.stored {
                    self.unmark(*field, *id)
                } else {
                    !self.cache.contains_key(&(*field, *id))
                };
                if due {
                    mine.insert(*id);
                }
            }
        }
        if asked.values().all(|ids| ids.is_empty()) {
            return Ok(());
        }
        let lasting = def.stored || self.frames.last().is_some_and(|frame| frame.lasting);
        self.frames.push(Frame {
            compute,
            asked,
            results: BTreeMap::new(),
            lasting,
        });
        let result = self.sudo(|tx| match def.run {
            Run::Function(run) => tx.call_batch(run, ids),
            Run::Related(field) => tx.copy_related(field, ids),
        });
        let Some(frame) = self.frames.pop() else {
            return Err(Error::Bug("a computation lost its frame".to_string()));
        };
        if result.is_err() && def.stored {
            for (field, ids) in frame.asked {
                self.work.todo.entry(field).or_default().extend(ids);
            }
            return result;
        }
        result?;
        if !self.work.unborn.is_empty() {
            for (field, ids) in &frame.asked {
                for id in ids {
                    self.work.unborn.remove(&(*field, *id));
                }
            }
        }
        if !def.stored {
            let mut results = frame.results;
            for (field, ids) in frame.asked {
                let empty = self.reg.def(field)?.kind.empty();
                for id in ids {
                    let value = results.remove(&(field, id)).unwrap_or(empty.clone());
                    self.cache.insert((field, id), value);
                }
            }
        }
        Ok(())
    }

    fn copy_related(&mut self, field: FieldNo, ids: &[i64]) -> Res<()> {
        let def = self.reg.def(field)?;
        for id in ids {
            let value = self.value_along(&def.path, *id)?;
            let value = self.rounded(def, *id, def.kind.accept(value)?)?;
            self.put(def, *id, value)?;
        }
        Ok(())
    }

    /// Refuses a computation that reads a field which its dependencies don't cover: its result would not follow that
    /// field. In production it goes on, since a figure that may be old is better than a page that doesn't open.
    pub(super) fn observe(&self, field: FieldNo) -> Res<()> {
        let Some(frame) = self.frames.last().filter(|frame| frame.lasting) else {
            return Ok(());
        };
        let compute = self.reg.compute_def(frame.compute)?;
        let def = self.reg.def(field)?;
        // Who made a record and when never changes.
        let is_fixed = matches!(def.name.as_str(), "id" | "create_uid" | "create_date");
        if is_fixed || compute.known.contains(&field) {
            return Ok(());
        }
        let mut names = Vec::new();
        for own in &compute.fields {
            names.push(self.reg.full_name(self.reg.def(*own)?));
        }
        let text = format!(
            "the computation of {} reads {} but does not declare it in its dependencies or in reads",
            names.join(", "),
            self.reg.full_name(def)
        );
        self.complain(&text)
    }

    /// A mistake of a module that a test has to find and that users can live with.
    pub(super) fn complain(&self, text: &str) -> Res<()> {
        if self.strict {
            return Err(Error::Bug(text.to_string()));
        }
        platform::log("warning", text);
        Ok(())
    }

    /// These records got or lose this field's value: marks what depends on it.
    pub(super) fn touch(&mut self, field: FieldNo, ids: &[i64]) -> Res<()> {
        let def = self.reg.def(field)?;
        self.follow_triggers(&def.triggers, ids)
    }

    /// A computed link has found its target: marks what depends on the links from the other side.
    pub(super) fn touch_targets(&mut self, field: FieldNo, id: i64) -> Res<()> {
        for trigger in &self.reg.def(field)?.triggers {
            if trigger.back.first() == Some(&Back::Follow(field)) {
                self.follow_triggers(std::slice::from_ref(trigger), &[id])?;
            }
        }
        Ok(())
    }

    pub(super) fn follow_triggers(&mut self, triggers: &[Trigger], ids: &[i64]) -> Res<()> {
        for trigger in triggers {
            let found = self.all_back(&trigger.back, ids)?;
            if found.is_empty() {
                continue;
            }
            for check in &trigger.checks {
                let due = self.work.checks.entry(*check).or_default();
                due.extend(found.iter().copied());
            }
            for field in &trigger.fields {
                self.mark(*field, &found)?;
            }
        }
        Ok(())
    }

    /// Marks the values, and what depends on those that weren't marked yet.
    pub(super) fn mark(&mut self, field: FieldNo, ids: &[i64]) -> Res<()> {
        if self.work.doubts.is_empty() {
            self.work.causes.clear();
        }
        let mut open: Vec<(FieldNo, Vec<i64>, Option<usize>)> = vec![(field, ids.to_vec(), None)];
        while let Some((field, ids, cause)) = open.pop() {
            let is_writable = self.reg.def(field)?.writable;
            let mut new = Vec::new();
            for id in ids {
                if self.is_safe(field, id) {
                    continue;
                }
                let is_new = self.work.todo.entry(field).or_default().insert(id);
                if is_writable {
                    self.doubt((field, id), is_new, cause);
                }
                if is_new {
                    new.push(id);
                }
            }
            if self.work.todo.get(&field).is_some_and(|ids| ids.is_empty()) {
                self.work.todo.remove(&field);
            }
            if new.is_empty() {
                continue;
            }
            // One note for all that follows: thousands of values can have thousands of causes.
            self.work.last_cause = self.work.last_cause.saturating_add(1);
            let ids = new.clone();
            let cause = Cause { field, ids };
            self.work.causes.insert(self.work.last_cause, cause);
            for trigger in &self.reg.def(field)?.triggers {
                let found = self.all_back(&trigger.back, &new)?;
                for check in &trigger.checks {
                    let due = self.work.checks.entry(*check).or_default();
                    due.extend(found.iter().copied());
                }
                for next in &trigger.fields {
                    open.push((*next, found.clone(), Some(self.work.last_cause)));
                }
            }
        }
        Ok(())
    }

    /// Notes for whose sake a value was marked. What was marked for its own sake is beyond doubt.
    fn doubt(&mut self, value: (FieldNo, i64), is_new: bool, cause: Option<usize>) {
        let Some(cause) = cause else {
            self.work.doubts.remove(&value);
            return;
        };
        if is_new || self.work.doubts.contains_key(&value) {
            self.work.doubts.entry(value).or_default().insert(cause);
        }
    }

    /// A computed value has changed, so what depends on it has to be computed.
    pub(super) fn clear_doubts(&mut self, def: &FieldDef, id: i64) -> Res<()> {
        if self.work.doubts.is_empty() {
            return Ok(());
        }
        for trigger in &def.triggers {
            for owner in self.all_back(&trigger.back, &[id])? {
                for field in &trigger.fields {
                    self.work.doubts.remove(&(*field, owner));
                }
            }
        }
        Ok(())
    }

    /// Computes first what these values were marked for. Those for which nothing has changed stay as they are.
    fn settle_doubts(&mut self, fields: &[FieldNo], ids: &[i64]) -> Res<()> {
        if self.work.doubts.is_empty() {
            return Ok(());
        }
        let mut causes = BTreeSet::new();
        let mut open = Vec::new();
        for field in fields {
            for id in ids {
                if let Some(found) = self.work.doubts.get(&(*field, *id)) {
                    open.push((*field, *id));
                    causes.extend(found.iter().copied());
                }
            }
        }
        let mut before: BTreeMap<FieldNo, BTreeSet<i64>> = BTreeMap::new();
        for cause in &causes {
            if let Some(cause) = self.work.causes.get(cause) {
                let all = before.entry(cause.field).or_default();
                all.extend(cause.ids.iter().copied());
            }
        }
        for (field, ids) in before {
            let ids: Vec<i64> = ids.into_iter().collect();
            self.ensure(self.reg.def(field)?, &ids)?;
        }
        // The next value with the same cause has nothing to wait for. If one of these is marked again, that is a new
        // cause.
        for cause in causes {
            if let Some(cause) = self.work.causes.get_mut(&cause) {
                cause.ids = Vec::new();
            }
        }
        for (field, id) in open {
            if self.work.doubts.contains_key(&(field, id)) {
                self.unmark(field, id);
            }
        }
        Ok(())
    }

    /// The value counts as given, so it isn't computed.
    pub(super) fn unmark(&mut self, field: FieldNo, id: i64) -> bool {
        self.work.doubts.remove(&(field, id));
        let Some(ids) = self.work.todo.get_mut(&field) else {
            return false;
        };
        let was_there = ids.remove(&id);
        if ids.is_empty() {
            self.work.todo.remove(&field);
        }
        was_there
    }

    pub(super) fn is_due(&self, field: FieldNo, id: i64) -> bool {
        self.work
            .todo
            .get(&field)
            .is_some_and(|ids| ids.contains(&id))
    }

    /// Being written, or being computed from the very state that has changed.
    fn is_safe(&self, field: FieldNo, id: i64) -> bool {
        self.shields
            .iter()
            .any(|shield| shield.fields.contains(&field) && shield.ids.contains(&id))
            || self.frames.iter().any(|frame| is_asked(frame, field, id))
    }

    /// From records at the end of a path to those at its start, over the links as they are now.
    fn all_back(&self, back: &[Back], ids: &[i64]) -> Res<Vec<i64>> {
        let found = self.walk_back(back, ids, usize::MAX)?;
        Ok(found.unwrap_or_default())
    }

    /// The same, or `None` as soon as these are more than `most`.
    pub(super) fn walk_back(
        &self,
        back: &[Back],
        ids: &[i64],
        most: usize,
    ) -> Res<Option<Vec<i64>>> {
        let mut here = ids.to_vec();
        for step in back {
            let mut next = Vec::new();
            match step {
                Back::Owners(field) => {
                    let (model, slot) = self.place(*field)?;
                    let table = self.store.table(model)?;
                    for id in &here {
                        next.extend(table.owners(slot, *id));
                        if next.len() > most {
                            return Ok(None);
                        }
                    }
                }
                Back::Follow(field) => {
                    let (model, slot) = self.place(*field)?;
                    let table = self.store.table(model)?;
                    for id in &here {
                        let value = table.value(*id, slot);
                        next.extend(value.map_or(Vec::new(), |value| value.ids()));
                    }
                }
            }
            if next.len() > 1 {
                next.sort();
                next.dedup();
            }
            here = next;
        }
        Ok(Some(here))
    }

    fn place(&self, field: FieldNo) -> Res<(ModelNo, usize)> {
        let def = self.reg.def(field)?;
        let slot = def
            .slot
            .ok_or_else(|| crate::store::no_slot(def.name.as_str()))?;
        Ok((def.model, slot))
    }

    /// Computes everything that is marked. The registry has no circles, so few rounds are enough; if they aren't, a
    /// wrong total must not be committed.
    pub(super) fn recompute(&mut self) -> Res<()> {
        for _ in 0..MAX_ROUNDS {
            let due: Vec<FieldNo> = self.work.todo.keys().copied().collect();
            if due.is_empty() {
                return Ok(());
            }
            for field in due {
                let Some(ids) = self.work.todo.get(&field) else {
                    continue;
                };
                let ids: Vec<i64> = ids.iter().copied().collect();
                self.ensure(self.reg.def(field)?, &ids)?;
            }
        }
        let field = self.work.todo.keys().next().copied();
        let name = match field {
            Some(field) => self.reg.full_name(self.reg.def(field)?),
            None => String::new(),
        };
        Err(Error::Bug(format!(
            "the computation of {name} does not settle"
        )))
    }
}

fn is_asked(frame: &Frame, field: FieldNo, id: i64) -> bool {
    frame.asked.get(&field).is_some_and(|ids| ids.contains(&id))
}

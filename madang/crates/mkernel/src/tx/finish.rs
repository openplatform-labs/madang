//! The end of a transaction, and what `Db` needs besides.

use super::review::Later;
use super::{Mode, Tx};
use crate::def::field::DefaultSpec;
use crate::def::registry::{CheckRule, FieldDef, FieldNo, Run};
use crate::def::script::Batch;
use crate::disk::{Change, Commit};
use crate::store::Undo;
use mbase::{Error, Res};
use std::collections::BTreeSet;

impl Tx<'_> {
    pub(crate) fn finish(&mut self) -> Res<()> {
        if let Some(error) = &self.failed {
            return Err(error.clone());
        }
        self.settle()?;
        let moved = self.track()?;
        self.settle()?;
        self.automate(&moved)
    }

    /// The final state of everything that was changed, or `None` if nothing was.
    pub(crate) fn commit(&self) -> Res<Option<Commit>> {
        if self.undo.is_empty() {
            return Ok(None);
        }
        let mut records = BTreeSet::new();
        let mut grown = BTreeSet::new();
        for change in &self.undo {
            match change {
                Undo::Insert { model, id, .. } => {
                    records.insert((*model, *id));
                    grown.insert(*model);
                }
                Undo::Remove { model, id, .. } => {
                    records.insert((*model, *id));
                }
                Undo::Set { field, id, .. } => {
                    records.insert((self.reg.def(*field)?.model, *id));
                }
            }
        }
        let mut changes = Vec::new();
        for model in grown {
            let next_id = self.store.table(model)?.next_id;
            changes.push(Change::Next { model, next_id });
        }
        for (model, id) in records {
            changes.push(match self.store.table(model)?.rows.get(id) {
                Some(row) => Change::Put {
                    model,
                    id,
                    row: row.clone(),
                },
                None => Change::Remove { model, id },
            });
        }
        Ok(Some(Commit {
            seq: self.seq(),
            changes,
        }))
    }

    /// Gives old records values for fields that are new in the program.
    /// Gives back what scripts have to fill: they may name records that this start only makes.
    pub(crate) fn fill_added(&mut self, fields: &[FieldNo]) -> Res<Later> {
        let mut later = Vec::new();
        for field in fields {
            let def = self.reg.def(*field)?;
            let ids: Vec<i64> = self.store.table(def.model)?.rows.ids();
            self.require(def, &ids);
            let is_scripted =
                matches!(def.default, Some(DefaultSpec::Script(_))) || self.is_scripted(def)?;
            if is_scripted {
                later.push((*field, ids));
                continue;
            }
            if def.compute.is_some() {
                self.mark(*field, &ids)?;
                continue;
            }
            let value = match &def.default {
                Some(DefaultSpec::Is(operand)) => {
                    let values = self.operand(operand, def, super::compile::This::None)?;
                    super::create::whole(def, values)
                }
                Some(DefaultSpec::From(run)) => run(self)?,
                // Old documents have no number of this kind.
                Some(DefaultSpec::Number(_) | DefaultSpec::Script(_)) | None => continue,
            };
            let value = def.kind.accept(value)?;
            for id in ids {
                self.put(def, id, value.clone())?;
            }
        }
        self.drop_reactions();
        Ok(later)
    }

    fn is_scripted(&self, def: &FieldDef) -> Res<bool> {
        let Some(compute) = def.compute else {
            return Ok(false);
        };
        let run = &self.reg.compute_def(compute)?.run;
        Ok(matches!(run, Run::Function(Batch::Script(_))))
    }

    /// Without this, the records from before would keep an empty field that has to have a value.
    fn require(&mut self, def: &FieldDef, ids: &[i64]) {
        for (place, check) in self.reg.checks.iter().enumerate() {
            if let CheckRule::Required(fields) = &check.rule
                && fields.contains(&def.no)
            {
                let due = self.work.checks.entry(place).or_default();
                due.extend(ids.iter().copied());
            }
        }
    }

    pub(crate) fn audit(&mut self) -> Res<()> {
        self.mode = Mode::Draft;
        for model in &self.reg.models {
            let table = self.store.table(model.no)?;
            if !table.is_sound(self.reg, model)? {
                return Err(Error::Bug(format!(
                    "the indexes of {} are wrong",
                    model.name
                )));
            }
            let ids: Vec<i64> = table.rows.ids();
            for field in &model.slots {
                self.audit_links(*field, &ids)?;
            }
            for check in &model.checks {
                self.work
                    .checks
                    .insert(*check, ids.iter().copied().collect());
            }
        }
        for compute in &self.reg.computes {
            for field in &compute.fields {
                let def = self.reg.def(*field)?;
                if def.stored && !def.writable {
                    let ids: Vec<i64> = self.store.table(def.model)?.rows.ids();
                    self.mark(*field, &ids)?;
                }
            }
        }
        // Marking goes on to what depends on a field. A value that someone has set would be lost there.
        let mut kept = Vec::new();
        for field in self.work.todo.keys() {
            if self.reg.def(*field)?.writable {
                kept.push(*field);
            }
        }
        for field in kept {
            self.work.todo.remove(&field);
        }
        self.work.doubts.clear();
        self.recompute()?;
        // What could be chosen once may not be on offer any more, such as an archived product.
        let checks = &self.reg.checks;
        self.work.checks.retain(|check, _| {
            let rule = checks.get(*check).map(|check| &check.rule);
            !matches!(rule, Some(CheckRule::Limit(_)))
        });
        self.check_open()?;
        if let Some(Undo::Set { field, id, old }) = self.undo.first() {
            let def = self.reg.def(*field)?;
            let new = self.ready(def, *id)?.value();
            return Err(Error::Bug(format!(
                "{} of #{id} is {old:?} but computes to {new:?}",
                self.reg.full_name(def)
            )));
        }
        Ok(())
    }

    fn audit_links(&self, field: FieldNo, ids: &[i64]) -> Res<()> {
        let def = self.reg.def(field)?;
        let Some(target) = def.target else {
            return Ok(());
        };
        for id in ids {
            for linked in self.ready(def, *id)?.ids() {
                if !self.has_row(target, linked)? {
                    return Err(Error::Bug(format!(
                        "{} of #{id} leads to #{linked}, which doesn't exist",
                        self.reg.full_name(def)
                    )));
                }
            }
        }
        Ok(())
    }

    /// All records as text, for tests and for support. It takes `sudo`.
    pub fn dump(&self) -> Res<String> {
        if !self.sudo {
            return Err(Error::Access("전체 자료를 볼 권한이 없습니다.".to_string()));
        }
        let mut lines = Vec::new();
        for model in &self.reg.models {
            let table = self.store.table(model.no)?;
            lines.push(format!("{} next {}", model.name, table.next_id));
            for (id, row) in table.rows.iter() {
                lines.push(format!("{} {id} {row:?}", model.name));
            }
        }
        Ok(lines.join("\n"))
    }
}

//! The only places that change the store. Each keeps an undo record and marks what depends on the change.

use super::{Mode, Tx};
use crate::def::kind::Kind;
use crate::def::registry::{FieldDef, ModelDef, ModelNo};
use crate::store::{Row, Seen, Undo, no_slot};
use crate::value::Value;
use mbase::{Error, Res, Round};

/// How many levels a tree may have. More would let computations along it nest too deeply.
const MAX_TREE_DEPTH: usize = 32;

impl Tx<'_> {
    /// Sets a stored value. `false` if it was the same already.
    pub(super) fn put(&mut self, def: &FieldDef, id: i64, value: Value) -> Res<bool> {
        let model = self.reg.model_def(def.model)?;
        let slot = def.slot.ok_or_else(|| no_slot(def.name.as_str()))?;
        let table = self.store.table(def.model)?;
        let old = table.value(id, slot).ok_or_else(|| no_record(model, id))?;
        if old == Seen::of(&value) {
            return Ok(false);
        }
        self.check_targets(def, old, &value)?;
        if model.parent == Some(def.no) {
            self.check_tree(def, id, &value)?;
        }
        // What depends on a computed value was marked along with it, before anyone could read either.
        let is_result = !self.frames.is_empty();
        if !is_result && def.indexed && def.kind.is_relation() {
            self.touch(def.no, &[id])?;
        }
        let set = self.store.table_mut(def.model)?.set(id, slot, &value)?;
        let old = set.ok_or_else(|| no_record(model, id))?;
        self.remember(def, id, &old);
        self.undo.push(Undo::Set {
            field: def.no,
            id,
            old,
        });
        if is_result {
            self.clear_doubts(def, id)?;
            self.touch_targets(def.no, id)?;
        } else {
            self.touch(def.no, &[id])?;
        }
        self.forget_change(model);
        Ok(true)
    }

    /// Notes what the history and the hooks need to know.
    fn remember(&mut self, def: &FieldDef, id: i64, old: &Value) {
        if self.mode == Mode::Draft {
            return;
        }
        let record = (def.model, id);
        if def.tracked && !self.work.created.contains(&record) {
            let before = self.work.before.entry(record).or_default();
            before.entry(def.no).or_insert(old.clone());
        }
        if self.work.unborn.contains(&(def.no, id)) {
            return;
        }
        for hook in &def.hooks {
            self.work.hooks.entry(*hook).or_default().insert(id);
        }
    }

    /// Adds a record. `given` are the computed fields whose values are in the row already.
    pub(super) fn add_row(
        &mut self,
        model: &ModelDef,
        row: Vec<Value>,
        given: &[&FieldDef],
    ) -> Res<i64> {
        for (field, value) in model.slots.iter().zip(row.iter()) {
            let def = self.reg.def(*field)?;
            if def.indexed && def.kind.is_relation() {
                self.check_targets(def, Seen::Null, value)?;
            }
            if let (true, Value::Ref(above)) = (model.parent == Some(*field), value)
                && self.ancestors(def, *above)?.len() >= MAX_TREE_DEPTH
            {
                return Err(too_deep(def));
            }
        }
        let table = self.store.table_mut(model.no)?;
        let id = table.next_id;
        table.next_id = id.checked_add(1).ok_or(Error::Overflow)?;
        let mut row = row;
        if let Some(first) = row.first_mut() {
            *first = Value::Int(id);
        }
        table.insert(id, Row::new(&row)?)?;
        self.undo.push(Undo::Insert {
            model: model.no,
            id,
            next_id: id,
        });
        self.work.created.insert((model.no, id));
        self.shielded(given, &[id], |tx| {
            for field in &model.slots {
                let def = tx.reg.def(*field)?;
                if def.compute.is_some() {
                    tx.mark(*field, &[id])?;
                }
                if !def.hooks.is_empty() && tx.is_due(*field, id) {
                    tx.work.unborn.insert((*field, id));
                }
            }
            Ok(())
        })?;
        for check in &model.checks {
            self.work.checks.entry(*check).or_default().insert(id);
        }
        self.follow_triggers(&model.arrivals, &[id])?;
        self.forget_change(model);
        Ok(id)
    }

    /// Takes a record out. Nothing may point to it any more.
    pub(super) fn drop_row(&mut self, model: &ModelDef, id: i64) -> Res<()> {
        let removed = self.store.table_mut(model.no)?.remove(id)?;
        let row = removed.ok_or_else(|| no_record(model, id))?;
        self.undo.push(Undo::Remove {
            model: model.no,
            id,
            row,
        });
        for field in &model.slots {
            self.unmark(*field, id);
            self.work.unborn.remove(&(*field, id));
        }
        self.work.created.remove(&(model.no, id));
        self.forget_change(model);
        Ok(())
    }

    fn forget_change(&mut self, model: &ModelDef) {
        self.cache.clear();
        self.last_found = None;
        self.access.records.clear();
        // Who may do what comes from these tables, and from trees by way of `child_of`.
        let decides = matches!(
            model.name.as_str(),
            "res.users" | "res.groups" | "ir.access"
        );
        if decides || model.parent.is_some() {
            self.access.plans.clear();
        }
    }

    /// A stored link always leads to a record.
    fn check_targets(&self, def: &FieldDef, old: Seen, new: &Value) -> Res<()> {
        let Some(target) = def.target else {
            return Ok(());
        };
        let rows = &self.store.table(target)?.rows;
        for id in new.ids() {
            if !rows.has(*id) && !old.ids().contains(id) {
                return Err(Error::NotFound(format!(
                    "'{}'에서 고른 {}이(가) 없습니다. 이미 삭제되었을 수 있습니다.",
                    def.label,
                    self.reg.model_def(target)?.label
                )));
            }
        }
        Ok(())
    }

    /// A record can't be above itself, and with all that is below it, it has to fit under its new parent.
    fn check_tree(&self, def: &FieldDef, id: i64, parent: &Value) -> Res<()> {
        let Value::Ref(parent) = parent else {
            return Ok(());
        };
        let above = self.ancestors(def, *parent)?;
        if above.contains(&id) {
            return Err(Error::Invalid(format!(
                "'{}'에 자기 자신이나 자기 아래에 있는 것은 고를 수 없습니다.",
                def.label
            )));
        }
        let table = self.store.table(def.model)?;
        let slot = def.slot.ok_or_else(|| no_slot(def.name.as_str()))?;
        let mut level = vec![id];
        for _ in above.len()..MAX_TREE_DEPTH {
            level = level
                .iter()
                .flat_map(|id| table.owners(slot, *id))
                .collect();
            if level.is_empty() {
                return Ok(());
            }
        }
        Err(too_deep(def))
    }

    /// The record and all above it in its tree, from the bottom up.
    pub(super) fn ancestors(&self, parent: &FieldDef, id: i64) -> Res<Vec<i64>> {
        let slot = parent.slot.ok_or_else(|| no_slot(parent.name.as_str()))?;
        let table = self.store.table(parent.model)?;
        let mut found = vec![id];
        let mut here = id;
        while let Some(Seen::Ref(above)) = table.value(here, slot) {
            if found.len() >= MAX_TREE_DEPTH {
                return Err(too_deep(parent));
            }
            here = above;
            found.push(here);
        }
        Ok(found)
    }

    /// An amount as its currency writes it. Without a currency it stays as it is.
    pub(super) fn rounded(&mut self, def: &FieldDef, id: i64, value: Value) -> Res<Value> {
        let (Kind::Money { .. }, Value::Dec(amount)) = (&def.kind, &value) else {
            return Ok(value);
        };
        let Value::Ref(currency) = self.value_along(&def.currency, id)? else {
            return Ok(value);
        };
        let Some(target) = def.currency.last() else {
            return Ok(value);
        };
        let target = self.reg.target_of(self.reg.def(*target)?)?;
        let rounding = self.reg.named(self.reg.model_def(target)?, "rounding")?;
        match self.value_at(self.reg.def(rounding)?, currency)? {
            Value::Dec(step) if step.is_positive() => {
                Ok(Value::Dec(amount.round_step(step, Round::HalfUp)?))
            }
            _ => Ok(value),
        }
    }

    pub(super) fn has_row(&self, model: ModelNo, id: i64) -> Res<bool> {
        Ok(self.store.table(model)?.rows.has(id))
    }
}

fn too_deep(parent: &FieldDef) -> Error {
    Error::Invalid(format!("'{}' 단계가 너무 깊습니다.", parent.label))
}

pub(super) fn no_record(model: &ModelDef, id: i64) -> Error {
    Error::NotFound(format!(
        "{} #{id}이(가) 없습니다. 이미 삭제되었을 수 있습니다.",
        model.label
    ))
}

use super::Tx;
use super::change::no_record;
use crate::def::kind::Kind;
use crate::def::registry::{FieldDef, FieldNo, ModelNo, Step};
use crate::def::rules::Access;
use crate::store::{Seen, no_slot};
use crate::value::Value;
use mbase::{Date, DateTime, Dec, Error, Res};

/// Reading by path: `tx.text("sale.order", id, "partner_id.name")`. Where a many2one on the way is empty, the result is
/// an empty value. The user needs read access to every record on the way, unless in `sudo`.
impl Tx<'_> {
    pub fn get(&mut self, model: &str, id: i64, path: &str) -> Res<Value> {
        let mut model = self.reg.model(model)?;
        let mut id = id;
        let mut names = path.split('.').peekable();
        loop {
            let name = names.next().unwrap_or_default();
            let def = self.reg.def(self.reg.named(model, name)?)?;
            self.check_reading(model.no, &[id], &[def])?;
            let value = self.value_of(def, id)?;
            if names.peek().is_none() {
                return self.sorted(def, value);
            }
            let target = self.reg.target_of(def)?;
            match value {
                Value::Ref(next) => id = next,
                Value::Refs(_) => {
                    return Err(Error::Bug(format!(
                        "{path} goes through several records, use links"
                    )));
                }
                _ => {
                    let rest: Vec<&str> = names.collect();
                    let last = self.reg.walk(target, &rest.join("."))?;
                    let last = last.last().map(|last| self.reg.def(*last)).transpose()?;
                    return Ok(last.map_or(Value::Null, |def| def.kind.empty()));
                }
            }
            model = self.reg.model_def(target)?;
        }
    }

    pub fn flag(&mut self, model: &str, id: i64, path: &str) -> Res<bool> {
        match self.get(model, id, path)? {
            Value::Bool(value) => Ok(value),
            _ => Err(wrong(model, path, "boolean")),
        }
    }

    pub fn int(&mut self, model: &str, id: i64, path: &str) -> Res<i64> {
        match self.get(model, id, path)? {
            Value::Int(value) => Ok(value),
            _ => Err(wrong(model, path, "integer")),
        }
    }

    /// A decimal or an amount.
    pub fn dec(&mut self, model: &str, id: i64, path: &str) -> Res<Dec> {
        match self.get(model, id, path)? {
            Value::Dec(value) => Ok(value),
            _ => Err(wrong(model, path, "decimal")),
        }
    }

    /// A text or the key of a choice. An empty one is `""`.
    pub fn text(&mut self, model: &str, id: i64, path: &str) -> Res<String> {
        match self.get(model, id, path)? {
            Value::Text(value) => Ok(value),
            Value::Null => Ok(String::new()),
            _ => Err(wrong(model, path, "text")),
        }
    }

    pub fn date(&mut self, model: &str, id: i64, path: &str) -> Res<Option<Date>> {
        match self.get(model, id, path)? {
            Value::Date(value) => Ok(Some(value)),
            Value::Null => Ok(None),
            _ => Err(wrong(model, path, "date")),
        }
    }

    pub fn datetime(&mut self, model: &str, id: i64, path: &str) -> Res<Option<DateTime>> {
        match self.get(model, id, path)? {
            Value::DateTime(value) => Ok(Some(value)),
            Value::Null => Ok(None),
            _ => Err(wrong(model, path, "datetime")),
        }
    }

    /// The id behind a many2one.
    pub fn link(&mut self, model: &str, id: i64, path: &str) -> Res<Option<i64>> {
        match self.get(model, id, path)? {
            Value::Ref(value) => Ok(Some(value)),
            Value::Null => Ok(None),
            _ => Err(wrong(model, path, "many2one")),
        }
    }

    /// The ids behind relations, each once. Every step may be a relation of any kind: `line_ids.tax_ids`. The records of
    /// one x2many come in the order of their model, archived ones too.
    pub fn links(&mut self, model: &str, id: i64, path: &str) -> Res<Vec<i64>> {
        let mut model = self.reg.model(model)?;
        let mut here = vec![id];
        for name in path.split('.') {
            let def = self.reg.def(self.reg.named(model, name)?)?;
            self.check_reading(model.no, &here, &[def])?;
            let mut next: Vec<i64> = Vec::new();
            for id in here {
                let value = self.value_of(def, id)?;
                for id in self.sorted(def, value)?.ids() {
                    next.push(*id);
                }
            }
            model = self.reg.model_def(self.reg.target_of(def)?)?;
            here = once(&next);
        }
        Ok(here)
    }

    /// The sum of a number over records.
    pub fn sum(&mut self, model: &str, ids: &[i64], path: &str) -> Res<Dec> {
        let mut total = Dec::ZERO;
        for id in ids {
            let value = match self.get(model, *id, path)? {
                Value::Dec(value) => value,
                Value::Int(value) => Dec::from_int(value)?,
                _ => return Err(wrong(model, path, "number")),
            };
            total = total.add(value)?;
        }
        Ok(total)
    }

    pub fn exists(&self, model: &str, id: i64) -> Res<bool> {
        self.has_row(self.reg.model(model)?.no, id)
    }

    /// Several fields of many records, one row for each record, for lists on screens. Quicker than one `get` for each
    /// value. What lies behind a record that the user may not read is left empty, as in a search, so that one such row
    /// doesn't keep the others from them.
    pub fn read(&mut self, model: &str, ids: &[i64], paths: &[&str]) -> Res<Vec<Vec<Value>>> {
        let known = self.reg.model(model)?;
        self.check_reading(known.no, ids, &[])?;
        let mut rows: Vec<Vec<Value>> = ids.iter().map(|_| Vec::new()).collect();
        for path in paths {
            let steps = self.visible_steps(known.no, path)?;
            if let [only] = steps.as_slice() {
                self.ensure(self.reg.def(only.field)?, ids)?;
            }
            for (id, row) in ids.iter().zip(rows.iter_mut()) {
                row.push(self.shown_value(&steps, *id)?);
            }
        }
        Ok(rows)
    }

    /// What a screen shows of a path: neither ids of records that the user may not read nor anything behind them.
    pub(super) fn shown_value(&mut self, path: &[Step], id: i64) -> Res<Value> {
        let value = self.value_seen(path, id)?;
        let Some(last) = path.last() else {
            return Ok(value);
        };
        let def = self.reg.def(last.field)?;
        match (value, def.target) {
            (Value::Refs(ids), Some(target)) => {
                let ids = self.readable(target, &ids)?;
                self.sorted(def, Value::Refs(ids))
            }
            (value, _) => Ok(value),
        }
    }

    pub(super) fn readable(&mut self, model: ModelNo, ids: &[i64]) -> Res<Vec<i64>> {
        let mut found = Vec::new();
        for id in ids {
            if self.may_read(model, *id)? {
                found.push(*id);
            }
        }
        Ok(found)
    }

    /// What a record is called on screens.
    pub fn label(&mut self, model: &str, id: i64) -> Res<String> {
        let model = self.reg.model(model)?;
        let title: Vec<&FieldDef> = match model.title {
            Some(title) => vec![self.reg.def(title)?],
            None => Vec::new(),
        };
        self.check_reading(model.no, &[id], &title)?;
        self.title(model.no, id)
    }

    /// What the record behind a many2one is called, or `""`. The user has to read this record, not that one. See
    /// `name_of`.
    pub fn link_label(&mut self, model: &str, id: i64, path: &str) -> Res<String> {
        let Some(target) = self.link(model, id, path)? else {
            return Ok(String::new());
        };
        let last = self.reg.walk(self.reg.model(model)?.no, path)?;
        let last = last.last().ok_or_else(|| wrong(model, path, "many2one"))?;
        self.known_title(self.reg.target_of(self.reg.def(*last)?)?, target)
    }

    /// The name of a record without an access check.
    pub(super) fn title(&mut self, model: ModelNo, id: i64) -> Res<String> {
        let model = self.reg.model_def(model)?;
        if let Some(title) = model.title
            && let Value::Text(text) = self.value_of(self.reg.def(title)?, id)?
        {
            return Ok(text);
        }
        Ok(format!("{} #{id}", model.label))
    }

    /// The value of a field without an access check. The ids of an x2many are in ascending order.
    pub(super) fn value_of(&mut self, def: &FieldDef, id: i64) -> Res<Value> {
        if def.is_alias() {
            return self.value_along(&def.path, id);
        }
        self.value_at(def, id)
    }

    /// The same for a field that isn't related.
    pub(super) fn value_at(&mut self, def: &FieldDef, id: i64) -> Res<Value> {
        self.observe(def.no)?;
        if let Some(inverse) = def.inverse {
            let back = self.reg.def(inverse)?;
            let slot = back.slot.ok_or_else(|| no_slot(back.name.as_str()))?;
            self.ensure_links(back)?;
            return Ok(Value::Refs(self.store.table(back.model)?.owners(slot, id)));
        }
        self.ensure(def, &[id])?;
        Ok(self.ready(def, id)?.value())
    }

    /// If the link of the lines is computed, all of them have to be known to say which ones point here.
    fn ensure_links(&mut self, link: &FieldDef) -> Res<()> {
        let Some(due) = self.work.todo.get(&link.no) else {
            return Ok(());
        };
        let due: Vec<i64> = due.iter().copied().collect();
        self.ensure(link, &due)
    }

    /// The value at the end of steps that `Registry::walk` found, or an empty one if a link on the way is.
    pub(super) fn value_along(&mut self, path: &[FieldNo], id: i64) -> Res<Value> {
        let Some((last, inner)) = path.split_last() else {
            return Ok(Value::Null);
        };
        let last = self.reg.def(*last)?;
        match self.follow(inner, id)? {
            Some(id) => self.value_at(last, id),
            None => Ok(last.kind.empty()),
        }
    }

    /// The record that a chain of many2one leads to.
    pub(super) fn follow(&mut self, path: &[FieldNo], id: i64) -> Res<Option<i64>> {
        let mut here = id;
        for step in path {
            let def = self.reg.def(*step)?;
            self.observe(def.no)?;
            self.ensure(def, &[here])?;
            match self.ready(def, here)? {
                Seen::Ref(next) => here = next,
                Seen::Null => return Ok(None),
                _ => return Err(Error::Bug(format!("{} is not a many2one", def.name))),
            }
        }
        Ok(Some(here))
    }

    /// The value at the end of a path that a search or a report names, or an empty one if the path leads through a record
    /// that the user may not read.
    pub(super) fn value_seen(&mut self, path: &[Step], id: i64) -> Res<Value> {
        let Some((last, inner)) = path.split_last() else {
            return Ok(Value::Null);
        };
        let last = self.reg.def(last.field)?;
        match self.follow_seen(inner, id)? {
            Some(id) => self.value_at(last, id),
            None => Ok(last.kind.empty()),
        }
    }

    pub(super) fn follow_seen(&mut self, path: &[Step], id: i64) -> Res<Option<i64>> {
        let mut here = id;
        for step in path {
            match self.follow(&[step.field], here)? {
                Some(next) if self.may_pass(step, next)? => here = next,
                _ => return Ok(None),
            }
        }
        Ok(Some(here))
    }

    /// Whether a path may go on in the record that this step has led to.
    pub(super) fn may_pass(&mut self, step: &Step, id: i64) -> Res<bool> {
        if !step.guarded {
            return Ok(true);
        }
        let target = self.reg.target_of(self.reg.def(step.field)?)?;
        self.may_read(target, id)
    }

    /// A value that `ensure` has made ready.
    pub(super) fn ready(&self, def: &FieldDef, id: i64) -> Res<Seen<'_>> {
        let found = match def.slot {
            Some(slot) => self.store.table(def.model)?.value(id, slot),
            None => self.cache.get(&(def.no, id)).map(Seen::of),
        };
        match found {
            Some(value) => Ok(value),
            None => Err(no_record(self.reg.model_def(def.model)?, id)),
        }
    }

    pub(super) fn sorted(&mut self, def: &FieldDef, value: Value) -> Res<Value> {
        let (Value::Refs(ids), Some(target)) = (&value, def.target) else {
            return Ok(value);
        };
        Ok(Value::Refs(self.in_order(target, ids)?))
    }

    /// The user may read these records and fields.
    fn check_reading(&mut self, model: ModelNo, ids: &[i64], fields: &[&FieldDef]) -> Res<()> {
        if self.sudo {
            return Ok(());
        }
        for def in fields {
            self.check_field(def)?;
        }
        self.check_records(model, ids, Access::Read)
    }

    /// The currency of an amount.
    pub fn currency_of(&mut self, model: &str, id: i64, field: &str) -> Res<Option<i64>> {
        let def = self.reg.field(model, field)?;
        if !matches!(def.kind, Kind::Money { .. }) {
            return Err(wrong(model, field, "money"));
        }
        self.check_reading(def.model, &[id], &[def])?;
        Ok(self.value_along(&def.currency, id)?.as_ref_id())
    }
}

fn wrong(model: &str, path: &str, kind: &str) -> Error {
    Error::Bug(format!(
        "{model}.{path} is read as {kind} but has another type"
    ))
}

/// Drops repeated ids and keeps the order of the first ones.
pub(super) fn once(ids: &[i64]) -> Vec<i64> {
    let mut seen = std::collections::BTreeSet::new();
    ids.iter().copied().filter(|id| seen.insert(*id)).collect()
}

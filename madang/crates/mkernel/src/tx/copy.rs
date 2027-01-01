use super::Tx;
use crate::def::kind::Kind;
use crate::def::registry::{ModelDef, ModelNo};
use crate::def::rules::Access;
use crate::vals::{Cmd, Input, Vals};
use crate::value::Value;
use mbase::{Error, Res};

const MAX_DEPTH: usize = 8;

impl Tx<'_> {
    /// Makes a new record like this one. `vals` replaces values of the copy. Lines are copied if their field says
    /// `copy()`; numbers, states and computed values start anew.
    pub fn copy(&mut self, model: &str, id: i64, vals: Vals) -> Res<i64> {
        self.copy_as(model, id, vals, false)
    }

    /// A copy that goes on with the same piece of work, such as the rest of a delivery or a refund. It also has the
    /// fields that are `carried()`.
    pub fn carry_on(&mut self, model: &str, id: i64, vals: Vals) -> Res<i64> {
        self.copy_as(model, id, vals, true)
    }

    fn copy_as(&mut self, model: &str, id: i64, vals: Vals, is_same_work: bool) -> Res<i64> {
        let known = self.reg.model(model)?;
        self.check_records(known.no, &[id], Access::Read)?;
        let mut copy = self.copied(known, id, None, 0, is_same_work)?;
        for (name, input) in vals.into_entries() {
            copy.put(&name, input);
        }
        let made = self.create(model, copy)?;
        self.copy_extras(model, id, made)?;
        Ok(made)
    }

    fn copied(
        &mut self,
        model: &ModelDef,
        id: i64,
        parent: Option<&str>,
        depth: usize,
        is_same_work: bool,
    ) -> Res<Vals> {
        if depth > MAX_DEPTH {
            return Err(Error::Invalid("줄 안의 줄이 너무 깊습니다.".to_string()));
        }
        let mut vals = Vals::new();
        for field in &model.fields {
            let def = self.reg.def(*field)?;
            let is_left = !def.copied || (def.carried && !is_same_work);
            let skip = is_left || !def.writable || def.delegate;
            if skip || parent == Some(def.name.as_str()) || self.check_field(def).is_err() {
                continue;
            }
            let value = self.value_of(def, id)?;
            let value = self.sorted(def, value)?;
            let input = match (&def.kind, value) {
                (Kind::Many { inverse, .. }, Value::Refs(ids)) => {
                    let target = self.reg.target_of(def)?;
                    Input::Lines(self.copied_lines(target, &ids, inverse, depth, is_same_work)?)
                }
                (_, value) => Input::Value(value),
            };
            vals.put(&def.name, input);
        }
        Ok(vals)
    }

    fn copied_lines(
        &mut self,
        model: ModelNo,
        ids: &[i64],
        inverse: &str,
        depth: usize,
        is_same_work: bool,
    ) -> Res<Vec<Cmd>> {
        let model = self.reg.model_def(model)?;
        self.check_records(model.no, ids, Access::Read)?;
        let mut lines = Vec::new();
        for id in ids {
            let vals = self.copied(
                model,
                *id,
                Some(inverse),
                depth.saturating_add(1),
                is_same_work,
            )?;
            lines.push(Cmd::Create(vals));
        }
        Ok(lines)
    }
}

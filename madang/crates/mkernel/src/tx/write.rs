use super::change::no_record;
use super::read::once;
use super::{Mode, Tx};
use crate::def::kind::Kind;
use crate::def::registry::ModelDef;
use crate::def::rules::Access;
use crate::vals::{Input, Vals};
use crate::value::Value;
use mbase::Res;
use std::collections::BTreeSet;

impl<'a> Tx<'a> {
    /// Writes the same values to all these records.
    pub fn write(&mut self, model: &str, ids: &[i64], vals: Vals) -> Res<()> {
        let model = self.reg.model(model)?;
        let ids = once(ids);
        self.op(|tx| tx.write_in(model, &ids, vals))
    }

    /// Writes one field of one record.
    pub fn set<V: Into<Input>>(&mut self, model: &str, id: i64, field: &str, value: V) -> Res<()> {
        self.write(model, &[id], Vals::new().set(field, value))
    }

    /// The user has to have the right to the records before and after. Otherwise one could give a record away, or
    /// change one until a rule lets it pass.
    pub(super) fn write_in(&mut self, model: &'a ModelDef, ids: &[i64], vals: Vals) -> Res<()> {
        if ids.is_empty() || vals.is_empty() {
            return Ok(());
        }
        for id in ids {
            if !self.has_row(model.no, *id)? {
                return Err(no_record(model, *id));
            }
        }
        self.check_update(model, ids)?;
        let mut split = self.split(model, vals)?;
        let mut given = Vec::new();
        for (def, _) in &split.own {
            if def.compute.is_some() {
                given.push(*def);
            }
        }
        let changed = self.shielded(&given, ids, |tx| {
            let mut changed = BTreeSet::new();
            for (def, value) in &split.own {
                for id in ids {
                    let value = match def.kind {
                        Kind::Money { .. } => tx.rounded(def, *id, value.clone())?,
                        Kind::One { .. } | Kind::Links { .. } => {
                            let old = tx.ready(def, *id)?.value();
                            tx.check_choice(def, &old, value)?;
                            tx.with_unseen(def, &old, value)?
                        }
                        _ => value.clone(),
                    };
                    tx.note_written(def, *id);
                    if tx.put(def, *id, value)? {
                        changed.insert(*id);
                    }
                    // Only now that nothing can refuse the value, or a pending computation would be lost with it.
                    tx.unmark(def.no, *id);
                    tx.work.unborn.remove(&(def.no, *id));
                }
            }
            for (def, commands) in std::mem::take(&mut split.lines) {
                for id in ids {
                    if tx.change_lines(def, *id, commands.clone())? {
                        changed.insert(*id);
                    }
                }
            }
            for id in ids {
                tx.write_elsewhere(*id, &split)?;
                tx.run_inverse(*id, &split)?;
            }
            Ok(changed)
        })?;
        self.stamp(model, changed)?;
        self.check_update(model, ids)
    }

    /// In a draft the record may be new and not fit any rule yet.
    fn check_update(&mut self, model: &ModelDef, ids: &[i64]) -> Res<()> {
        let is_new = |id: &i64| self.work.created.contains(&(model.no, *id));
        if self.mode == Mode::Draft && ids.iter().all(is_new) {
            return Ok(());
        }
        self.check_records(model.no, ids, Access::Update)
    }

    pub(super) fn stamp(&mut self, model: &ModelDef, ids: BTreeSet<i64>) -> Res<()> {
        let stamps = [
            ("write_seq", Value::Int(self.seq())),
            ("write_uid", Value::Ref(self.uid)),
            ("write_date", Value::DateTime(self.now)),
        ];
        for (name, value) in stamps {
            let def = self.reg.def(self.reg.named(model, name)?)?;
            for id in &ids {
                if self.has_row(model.no, *id)? {
                    self.put(def, *id, value.clone())?;
                }
            }
        }
        Ok(())
    }
}

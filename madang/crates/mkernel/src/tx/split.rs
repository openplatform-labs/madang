use super::Tx;
use crate::def::kind::Kind;
use crate::def::registry::{FieldDef, FieldNo, ModelDef};
use crate::def::rules::Access;
use crate::vals::{Cmd, Input, Vals};
use crate::value::Value;
use mbase::{Error, Res};
use std::collections::BTreeMap;

/// The values of one write, by what has to be done with them.
#[derive(Debug, Default)]
pub(super) struct Split<'r> {
    /// For the record itself. Links come first and amounts last, since rounding needs the currency.
    pub own: Vec<(&'r FieldDef, Value)>,
    pub lines: Vec<(&'r FieldDef, Vec<Cmd>)>,
    /// For the record at the end of these links.
    pub elsewhere: BTreeMap<Vec<FieldNo>, Vec<(&'r FieldDef, Input)>>,
    /// For the inverse function of a computed field.
    pub inverted: Vec<(&'r FieldDef, Value)>,
}

impl<'a> Tx<'a> {
    pub(super) fn split(&mut self, model: &ModelDef, vals: Vals) -> Res<Split<'a>> {
        let mut split = Split::default();
        for (name, input) in vals.into_entries() {
            let def = self.reg.def(self.reg.named(model, &name)?)?;
            if !def.writable {
                return Err(Error::Bug(format!(
                    "{} can't be written",
                    self.reg.full_name(def)
                )));
            }
            self.check_field(def)?;
            if let Some((last, holder)) = def.path.split_last() {
                let shown = self.reg.def(*last)?;
                split
                    .elsewhere
                    .entry(holder.to_vec())
                    .or_default()
                    .push((shown, input));
                continue;
            }
            let value = match input {
                Input::Lines(commands) if def.kind.is_x2many() => {
                    split.lines.push((def, commands));
                    continue;
                }
                Input::Lines(_) => {
                    let name = self.reg.full_name(def);
                    return Err(Error::Bug(format!("{name} takes one value, not lines")));
                }
                Input::Value(value) => value,
            };
            let value = def.kind.accept(value).map_err(|error| match error {
                Error::Invalid(text) => Error::Invalid(format!("'{}': {text}", def.label)),
                Error::Bug(text) => Error::Bug(format!("{}: {text}", self.reg.full_name(def))),
                other => other,
            })?;
            if def.inverse.is_some() {
                split
                    .lines
                    .push((def, vec![Cmd::Set(value.ids().to_vec())]));
                continue;
            }
            if def.invert.is_some() {
                split.inverted.push((def, value.clone()));
            }
            if def.stored {
                split.own.push((def, value));
            }
        }
        split.own.sort_by_key(|(def, _)| match def.kind {
            Kind::One { .. } | Kind::Links { .. } => 0,
            Kind::Money { .. } => 2,
            _ => 1,
        });
        Ok(split)
    }

    /// The user can only choose records that they may read.
    pub(super) fn check_choice(&mut self, def: &FieldDef, old: &Value, new: &Value) -> Res<()> {
        let Some(target) = def.target.filter(|_| !self.sudo) else {
            return Ok(());
        };
        let mut added = Vec::new();
        for id in new.ids() {
            // The right to a record that was just made is checked when it is complete.
            if !old.ids().contains(id) && !self.work.created.contains(&(target, *id)) {
                added.push(*id);
            }
        }
        self.check_records(target, &added, Access::Read)
    }

    /// A list of links from a user also keeps what they couldn't see: they don't know that they would take it off.
    /// Accepted lists are sorted.
    pub(super) fn with_unseen(&mut self, def: &FieldDef, old: &Value, new: &Value) -> Res<Value> {
        let (Kind::Links { .. }, Some(target)) = (&def.kind, def.target) else {
            return Ok(new.clone());
        };
        let mut ids = new.ids().to_vec();
        for id in old.ids() {
            if new.ids().binary_search(id).is_err() && !self.may_read(target, *id)? {
                ids.push(*id);
            }
        }
        def.kind.accept(Value::Refs(ids))
    }

    /// Writes the fields that this record only shows to the record that has them.
    pub(super) fn write_elsewhere(&mut self, id: i64, split: &Split) -> Res<()> {
        for (way, fields) in &split.elsewhere {
            let Some(holder) = self.follow(way, id)? else {
                for (def, input) in fields {
                    if !matches!(input, Input::Value(value) if *value == def.kind.empty() || value.is_empty())
                    {
                        return Err(Error::Invalid(format!(
                            "'{}'을(를) 적을 레코드가 아직 정해지지 않았습니다.",
                            def.label
                        )));
                    }
                }
                continue;
            };
            let mut vals = Vals::new();
            for (def, input) in fields {
                vals.put(&def.name, input.clone());
            }
            if let Some((def, _)) = fields.first() {
                let model = self.reg.model_def(def.model)?;
                self.op(|tx| tx.write_in(model, &[holder], vals))?;
            }
        }
        Ok(())
    }

    pub(super) fn run_inverse(&mut self, id: i64, split: &Split) -> Res<()> {
        for (def, value) in &split.inverted {
            if let Some(invert) = def.invert {
                self.note_written(def, id);
                invert(self, id, value)?;
            }
        }
        Ok(())
    }

    pub(super) fn note_written(&mut self, def: &FieldDef, id: i64) {
        if self.mode == super::Mode::Draft {
            self.work.written.insert((def.no, id));
        }
    }
}

//! Writes the history of tracked fields. This happens once before the commit, so a value that went back and forth
//! leaves no trace.

use super::Tx;
use super::automate::Moved;
use crate::def::kind::Kind;
use crate::def::registry::FieldDef;
use crate::vals;
use crate::vals::{Cmd, Vals};
use crate::value::Value;
use mbase::Res;

impl Tx<'_> {
    pub(super) fn track(&mut self) -> Res<Vec<Moved>> {
        self.op(|tx| tx.sudo(|tx| tx.write_history()))
    }

    fn write_history(&mut self) -> Res<Vec<Moved>> {
        let mut moved = Vec::new();
        for (model, id) in std::mem::take(&mut self.work.created) {
            let def = self.reg.model_def(model)?;
            if def.logged && self.has_row(model, id)? {
                self.add_entry(&def.name, id, "created", vals! {})?;
            }
        }
        for ((model, id), before) in std::mem::take(&mut self.work.before) {
            if !self.has_row(model, id)? {
                continue;
            }
            let (mut changes, mut fields) = (Vec::new(), Vec::new());
            for (field, old) in before {
                let def = self.reg.def(field)?;
                let new = self.ready(def, id)?.value();
                if new == old {
                    continue;
                }
                fields.push(field);
                let name = def.name.as_str();
                changes.push(Cmd::Create(if self.keeps_ids(def)? {
                    let target = self.reg.target_of(def)?;
                    let old = self.names_to_keep(target, old.ids())?;
                    let new = self.names_to_keep(target, new.ids())?;
                    vals! { "field" => name, "old_links" => old, "new_links" => new }
                } else {
                    let (old, new) = (self.shown(def, &old)?, self.shown(def, &new)?);
                    vals! { "field" => name, "old" => old, "new" => new }
                }));
            }
            if !changes.is_empty() {
                let name = self.reg.model_def(model)?.name.as_str();
                let entry =
                    self.add_entry(name, id, "changed", vals! { "change_ids" => changes })?;
                self.tell_followers(name, id, "log", entry)?;
                moved.push(Moved { model, id, fields });
            }
        }
        Ok(moved)
    }

    pub(super) fn add_entry(&mut self, model: &str, id: i64, kind: &str, vals: Vals) -> Res<i64> {
        let vals = vals
            .set("model", model)
            .set("res_id", id)
            .set("kind", kind)
            .set("user_id", self.uid)
            .set("date", self.now);
        self.create("mail.log", vals)
    }

    /// A value as people read it.
    pub(super) fn shown(&mut self, def: &FieldDef, value: &Value) -> Res<String> {
        Ok(match value {
            Value::Null => String::new(),
            Value::Bool(value) => (if *value { "예" } else { "아니요" }).to_string(),
            Value::Int(value) => value.to_string(),
            Value::Dec(value) => value.shown(),
            Value::Date(value) => value.to_string(),
            Value::DateTime(value) => value.korean_in(self.zone()),
            Value::Text(text) => match &def.kind {
                Kind::Choice(options) => options
                    .iter()
                    .find(|(key, _)| key == text)
                    .map_or(text.clone(), |(_, label)| label.clone()),
                _ => text.clone(),
            },
            Value::Ref(_) | Value::Refs(_) => {
                let target = self.reg.target_of(def)?;
                let mut titles = Vec::new();
                for id in value.ids() {
                    titles.push(if self.has_row(target, *id)? {
                        self.known_title(target, *id)?
                    } else {
                        format!("#{id}")
                    });
                }
                titles.join(", ")
            }
        })
    }
}

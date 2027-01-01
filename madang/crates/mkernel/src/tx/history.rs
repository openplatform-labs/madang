use super::Tx;
use crate::def::registry::{FieldDef, ModelDef};
use crate::def::rules::Access;
use crate::domain::{Domain, field};
use crate::vals;
use crate::value::Value;
use mbase::{DateTime, Error, Res};
use std::collections::BTreeSet;

/// One entry in the history of a record.
#[derive(Debug, Clone, PartialEq)]
pub struct LogEntry {
    /// 0 for what the running transaction has changed, since that is only written at its end.
    pub id: i64,
    pub at: Option<DateTime>,
    pub user: String,
    /// `created`, `changed`, `note` or `rule`, whose body has the name of the rule in its first line.
    pub kind: String,
    pub body: String,
    pub changes: Vec<LogChange>,
}

/// The old and the new value of a tracked field, as people read them.
#[derive(Debug, Clone, PartialEq)]
pub struct LogChange {
    pub label: String,
    pub old: String,
    pub new: String,
}

impl Tx<'_> {
    /// Adds a note to the history of a record that the user may read.
    pub fn post(&mut self, model: &str, id: i64, body: &str) -> Res<i64> {
        let known = self.reg.model(model)?;
        if !known.logged {
            return Err(Error::Bug(format!(
                "{model} keeps no history, declare it logged()"
            )));
        }
        self.check_present(known, id)?;
        self.check_history(known)?;
        self.op(|tx| {
            let entry = tx.sudo(|tx| tx.add_entry(model, id, "note", vals! { "body" => body }))?;
            tx.tell_followers(model, id, "log", entry)?;
            Ok(entry)
        })
    }

    /// The history of a record that the user may read, the newest entry first.
    pub fn history(&mut self, model: &str, id: i64) -> Res<Vec<LogEntry>> {
        self.latest_history(model, id, usize::MAX)
    }

    /// The first entries of `history`, without reading the others.
    pub fn latest_history(&mut self, model: &str, id: i64, limit: usize) -> Res<Vec<LogEntry>> {
        let known = self.reg.model(model)?;
        self.check_present(known, id)?;
        self.check_history(known)?;
        let entries = self.sudo(|tx| tx.search("mail.log", of_record(known, id)))?;
        let mut history = Vec::new();
        history.extend(self.unwritten(known, id)?);
        for entry in entries {
            if history.len() >= limit {
                break;
            }
            let changes = self.visible_changes(known, entry)?;
            let found = self.sudo(|tx| {
                Ok(LogEntry {
                    id: entry,
                    at: tx.datetime("mail.log", entry, "date")?,
                    user: tx.link_label("mail.log", entry, "user_id")?,
                    kind: tx.text("mail.log", entry, "kind")?,
                    body: tx.text("mail.log", entry, "body")?,
                    changes,
                })
            })?;
            if found.kind != "changed" || !found.changes.is_empty() {
                history.push(found);
            }
        }
        history.truncate(limit);
        Ok(history)
    }

    /// Whether there is a history that the user may read. A screen leaves it out otherwise.
    pub fn may_see_history(&mut self, model: &str) -> Res<bool> {
        let known = self.reg.model(model)?;
        Ok(known.logged && self.is_told_history(known)?)
    }

    pub(super) fn is_told_history(&mut self, model: &ModelDef) -> Res<bool> {
        if self.sudo || model.history_groups.is_empty() {
            return Ok(true);
        }
        for group in &model.history_groups {
            if self.has_group(group)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn check_history(&mut self, model: &ModelDef) -> Res<()> {
        if self.is_told_history(model)? {
            return Ok(());
        }
        Err(Error::Access(format!(
            "'{}'의 이력을 볼 권한이 없습니다.",
            model.label
        )))
    }

    /// What `track` will write about the record, so that a screen after an action shows it already.
    fn unwritten(&mut self, model: &ModelDef, id: i64) -> Res<Option<LogEntry>> {
        let record = (model.no, id);
        let is_created = model.logged && self.work.created.contains(&record);
        let mut changes = Vec::new();
        for (field, old) in self.work.before.get(&record).cloned().unwrap_or_default() {
            let def = self.reg.def(field)?;
            if self.check_field(def).is_err() {
                continue;
            }
            let new = self.sudo(|tx| tx.get(&model.name, id, &def.name))?;
            if new != old {
                let (old, new) = (self.told(def, &old)?, self.told(def, &new)?);
                changes.extend(difference(def, old, new));
            }
        }
        if !is_created && changes.is_empty() {
            return Ok(None);
        }
        let user = self.uid;
        Ok(Some(LogEntry {
            id: 0,
            at: Some(self.now),
            user: self.sudo(|tx| tx.label("res.users", user))?,
            kind: (if is_created { "created" } else { "changed" }).to_string(),
            body: String::new(),
            changes,
        }))
    }

    pub(super) fn check_present(&mut self, model: &ModelDef, id: i64) -> Res<()> {
        if !self.has_row(model.no, id)? {
            return Err(super::change::no_record(model, id));
        }
        self.check_records(model.no, &[id], Access::Read)
    }

    /// Without the changes to fields that the user may not see.
    pub(super) fn visible_changes(&mut self, model: &ModelDef, entry: i64) -> Res<Vec<LogChange>> {
        let mut visible = Vec::new();
        for change in self.sudo(|tx| tx.links("mail.log", entry, "change_ids"))? {
            let name = self.sudo(|tx| tx.text("mail.log.change", change, "field"))?;
            // A field may be gone after an update of the program.
            let Some(field) = model.names.get(&name) else {
                // Which of those that the company has added it was, without what was in it.
                let label = self.extra_named(&name)?;
                visible.extend(label.map(|label| LogChange {
                    label,
                    old: String::new(),
                    new: String::new(),
                }));
                continue;
            };
            let def = self.reg.def(*field)?;
            if self.check_field(def).is_err() {
                continue;
            }
            let kept =
                |name: &'static str| move |tx: &mut Tx| tx.text("mail.log.change", change, name);
            let (mut old, mut new) = (self.sudo(kept("old"))?, self.sudo(kept("new"))?);
            if self.keeps_ids(def)? {
                let (before, after) =
                    (self.sudo(kept("old_links"))?, self.sudo(kept("new_links"))?);
                old = self.link_to_tell(def, old, &before)?;
                new = self.link_to_tell(def, new, &after)?;
            }
            visible.extend(difference(def, old, new));
        }
        Ok(visible)
    }

    /// A value as this user may read it.
    fn told(&mut self, def: &FieldDef, value: &Value) -> Res<String> {
        if !self.keeps_ids(def)? {
            return self.sudo(|tx| tx.shown(def, value));
        }
        let target = self.reg.target_of(def)?;
        let kept = self.sudo(|tx| tx.names_to_keep(target, value.ids()))?;
        self.link_to_tell(def, String::new(), &kept)
    }

    pub(super) fn drop_history(&mut self, model: &ModelDef, ids: &BTreeSet<i64>) -> Res<()> {
        self.sudo(|tx| {
            for id in ids {
                let entries = tx.search("mail.log", of_record(model, *id))?;
                tx.delete("mail.log", &entries)?;
            }
            Ok(())
        })
    }
}

/// Nothing if the user can't tell the two apart: one record that is hidden from them came for another.
fn difference(def: &FieldDef, old: String, new: String) -> Option<LogChange> {
    let label = def.label.clone();
    (old != new).then_some(LogChange { label, old, new })
}

pub(super) fn of_record(model: &ModelDef, id: i64) -> Domain {
    field("res_id")
        .eq(id)
        .and(field("model").eq(model.name.as_str()))
}

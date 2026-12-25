//! Which names of linked records a person may hear, in the history of a record and when a check refuses one.

use super::Tx;
use super::plan::Plan;
use crate::def::registry::{FieldDef, ModelNo};
use crate::def::rules::Access;
use crate::system::SYSTEM_USER;
use mbase::Res;

/// Stands for the name of a record whose model tells its names only to who may read it.
const PRIVATE: &str = "비공개";

impl<'a> Tx<'a> {
    /// What the user calls a record that something they see leads to. Usually this is its name, also if they may not read
    /// it, but not if its model has `private_names`.
    pub fn name_of(&mut self, model: &str, id: i64) -> Res<String> {
        self.known_title(self.reg.model(model)?.no, id)
    }

    pub(super) fn known_title(&mut self, model: ModelNo, id: i64) -> Res<String> {
        if self.reg.model_def(model)?.private_names && !self.may_read(model, id)? {
            return Ok(PRIVATE.to_string());
        }
        self.title(model, id)
    }

    /// The same for a message, which a person reads even if the work was done with all rights.
    pub(super) fn heard_title(&mut self, model: ModelNo, id: i64) -> Res<String> {
        self.as_person(|tx| tx.known_title(model, id))
    }

    /// Whether the history has to know which records its names belong to, since not everybody may hear them.
    pub(super) fn keeps_ids(&self, def: &FieldDef) -> Res<bool> {
        Ok(match def.target {
            Some(target) => def.kind.is_x2many() || self.reg.model_def(target)?.private_names,
            None => false,
        })
    }

    /// The records of a one2many or many2many as the history keeps them: one line for each, with its id and its name at
    /// that time.
    pub(super) fn names_to_keep(&mut self, target: ModelNo, ids: &[i64]) -> Res<String> {
        let mut lines = Vec::new();
        for id in ids {
            let name = if self.has_row(target, *id)? {
                self.title(target, *id)?.replace(['\n', '\r'], " ")
            } else {
                format!("#{id}")
            };
            lines.push(format!("{id} {name}"));
        }
        Ok(lines.join("\n"))
    }

    /// What the user may hear of a link: `text` is from before the history knew which record it was, `kept` is what
    /// `names_to_keep` gave.
    pub(super) fn link_to_tell(&mut self, def: &FieldDef, text: String, kept: &str) -> Res<String> {
        let target = self.reg.target_of(def)?;
        if def.kind.is_x2many() {
            return self.names_to_tell(target, kept);
        }
        let (id, name) = kept.split_once(' ').unwrap_or(("", text.as_str()));
        Ok(
            if name.is_empty() || self.may_hear(target, id.parse().unwrap_or(0))? {
                name.to_string()
            } else {
                PRIVATE.to_string()
            },
        )
    }

    /// The names in what `names_to_keep` gave that the user may read. The others are counted.
    fn names_to_tell(&mut self, target: ModelNo, kept: &str) -> Res<String> {
        let mut names = Vec::new();
        let mut hidden = 0_usize;
        for line in kept.lines() {
            let (id, name) = line.split_once(' ').unwrap_or((line, ""));
            if self.may_hear(target, id.parse().unwrap_or(0))? {
                names.push(name);
            } else {
                hidden = hidden.saturating_add(1);
            }
        }
        Ok(match (names.is_empty(), hidden) {
            (_, 0) => names.join(", "),
            (true, _) => format!("{hidden}건"),
            (false, _) => format!("{} 외 {hidden}건", names.join(", ")),
        })
    }

    /// A record that is gone can't be checked any more, so only who sees all of its model hears its name.
    fn may_hear(&mut self, target: ModelNo, id: i64) -> Res<bool> {
        if self.sudo || matches!(*self.access_plan(target, Access::Read)?, Plan::Always(true)) {
            return Ok(true);
        }
        self.may_read(target, id)
    }

    /// Whether a message may name a record that the field `def` of `owner` leads to. Checks run with all rights, but a
    /// person reads what they say. A document shows the name behind a many2one to everybody who may read the document,
    /// unless the names are private.
    pub(super) fn may_name(&mut self, def: &FieldDef, owner: i64, linked: i64) -> Res<bool> {
        let target = self.reg.target_of(def)?;
        self.as_person(|tx| {
            if tx.may_read(target, linked)? {
                return Ok(true);
            }
            let is_shown = !def.kind.is_x2many() && !tx.reg.model_def(target)?.private_names;
            let is_on_document = is_shown && tx.check_field(def).is_ok();
            Ok(is_on_document && tx.may_read(def.model, owner)?)
        })
    }

    /// Runs `work` with the rights of the user, also inside of `sudo`.
    pub(super) fn as_person<T, F: FnOnce(&mut Tx<'a>) -> Res<T>>(&mut self, work: F) -> Res<T> {
        let before = std::mem::replace(&mut self.sudo, self.uid == SYSTEM_USER);
        let result = work(self);
        self.sudo = before;
        result
    }
}

//! Saving what a user typed into a form. Unlike `write`, this trusts neither the fields nor the state that they are for.

use super::Tx;
use crate::def::registry::ModelDef;
use crate::vals::{Cmd, Input, Vals};
use mbase::{Error, Res};

const MAX_DEPTH: usize = 8;

impl Tx<'_> {
    /// Creates a record, or writes the one that the user saw when its `write_seq` was `seen`. Refuses fields that users
    /// can't edit.
    pub fn save(&mut self, model: &str, id: Option<i64>, seen: i64, vals: Vals) -> Res<i64> {
        self.refuse_readonly(self.reg.model(model)?, &vals, 0)?;
        let Some(id) = id else {
            return self.create(model, vals);
        };
        self.check_seen(model, id, seen)?;
        self.write(model, &[id], vals)?;
        Ok(id)
    }

    /// Fails if someone else has written the record since the user saw it.
    pub fn check_seen(&mut self, model: &str, id: i64, seen: i64) -> Res<()> {
        if self.int(model, id, "write_seq")? == seen {
            return Ok(());
        }
        Err(Error::Conflict(
            "그사이 다른 사람이 이 내용을 고쳤습니다. 새로 불러온 뒤 다시 고쳐 주십시오."
                .to_string(),
        ))
    }

    pub(super) fn refuse_readonly(&self, model: &ModelDef, vals: &Vals, depth: usize) -> Res<()> {
        if depth > MAX_DEPTH {
            return Err(Error::Invalid("줄 안의 줄이 너무 깊습니다.".to_string()));
        }
        for (name, input) in vals.iter() {
            let def = self.reg.def(self.reg.named(model, name)?)?;
            if def.readonly {
                return Err(Error::Access(format!(
                    "'{}'은(는) 고칠 수 없습니다.",
                    def.label
                )));
            }
            let Input::Lines(commands) = input else {
                continue;
            };
            let target = self.reg.model_def(self.reg.target_of(def)?)?;
            for command in commands {
                if let Cmd::Create(vals) | Cmd::Update(_, vals) = command {
                    self.refuse_readonly(target, vals, depth.saturating_add(1))?;
                }
            }
        }
        Ok(())
    }
}

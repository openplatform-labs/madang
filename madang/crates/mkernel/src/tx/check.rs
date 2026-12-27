//! What has to hold before a commit.

use super::compile::This;
use super::{Mode, Tx};
use crate::def::kind::Kind;
use crate::def::registry::{CheckRule, FieldDef, FieldNo, ModelDef};
use crate::value::Value;
use mbase::{Error, Res};

const MAX_ROUNDS: usize = 100;

impl Tx<'_> {
    /// Computes what is due, runs the hooks that follow from it, and checks what has changed. A draft may be half filled
    /// in, so nothing is checked there.
    pub(super) fn settle(&mut self) -> Res<()> {
        if self.mode == Mode::Draft {
            return self.recompute();
        }
        for _ in 0..MAX_ROUNDS {
            self.recompute()?;
            if !self.work.hooks.is_empty() {
                self.op(|_| Ok(()))?;
                continue;
            }
            if self.work.checks.is_empty() {
                return Ok(());
            }
            self.check_open()?;
        }
        Err(Error::Bug(
            "hooks and computations cause each other without end".to_string(),
        ))
    }

    pub(super) fn check_open(&mut self) -> Res<()> {
        let before = std::mem::replace(&mut self.mode, Mode::Checking);
        let result = self.sudo(|tx| tx.run_checks());
        self.mode = before;
        result
    }

    fn run_checks(&mut self) -> Res<()> {
        for (check, ids) in std::mem::take(&mut self.work.checks) {
            let Some(check) = self.reg.checks.get(check) else {
                continue;
            };
            let model = self.reg.model_def(check.model)?;
            let ids = self.existing(check.model, ids)?;
            match &check.rule {
                CheckRule::Required(fields) => self.check_required(model, fields, &ids)?,
                CheckRule::Unique(unique) => self.check_unique(model, *unique, &ids)?,
                CheckRule::Company(field) => self.check_company(model, *field, &ids)?,
                CheckRule::Limit(field) => self.check_limit(model, *field, &ids)?,
                CheckRule::Function(run) if !ids.is_empty() => self.call_batch(*run, &ids)?,
                CheckRule::Function(_) => {}
            }
        }
        Ok(())
    }

    fn check_required(&mut self, model: &ModelDef, fields: &[FieldNo], ids: &[i64]) -> Res<()> {
        for id in ids {
            let mut missing = Vec::new();
            for field in fields {
                let def = self.reg.def(*field)?;
                if self.value_of(def, *id)?.is_empty() {
                    missing.push(def.label.as_str());
                }
            }
            if !missing.is_empty() {
                let missing = missing.join(", ");
                return Err(Error::Invalid(format!(
                    "{} '{}'에 필요한 값이 없습니다: {missing}",
                    model.label,
                    self.heard_title(model.no, *id)?
                )));
            }
        }
        Ok(())
    }

    pub(super) fn check_links_filled(&mut self, model: &ModelDef, id: i64) -> Res<()> {
        let mut links = Vec::new();
        for field in &model.slots {
            let def = self.reg.def(*field)?;
            if def.required && def.compute.is_none() && matches!(def.kind, Kind::One { .. }) {
                links.push(*field);
            }
        }
        self.check_required(model, &links, &[id])
    }

    pub(super) fn check_unique(&mut self, model: &ModelDef, place: usize, ids: &[i64]) -> Res<()> {
        let Some(unique) = model.uniques.get(place) else {
            return Ok(());
        };
        let when = self.compile(model.no, &unique.when, This::None)?;
        for id in ids {
            let twins = self.store.table(model.no)?.twins(place, *id);
            if twins.len() < 2 || self.has_empty_text(&unique.fields, *id)? {
                continue;
            }
            if !self.meets(&when, *id)? {
                continue;
            }
            for twin in twins {
                if twin != *id && self.meets(&when, twin)? {
                    return Err(Error::Invalid(unique.message.clone()));
                }
            }
        }
        Ok(())
    }

    fn has_empty_text(&self, fields: &[FieldNo], id: i64) -> Res<bool> {
        for field in fields {
            let def = self.reg.def(*field)?;
            if !def.kind.is_relation() && self.ready(def, id)?.is_empty() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn check_company(&mut self, model: &ModelDef, field: FieldNo, ids: &[i64]) -> Res<()> {
        let def = self.reg.def(field)?;
        let target = self.reg.model_def(self.reg.target_of(def)?)?;
        let (Some(own), Some(other)) = (model.company, target.company) else {
            return Ok(());
        };
        let (own, other) = (self.reg.def(own)?, self.reg.def(other)?);
        for id in ids {
            let company = self.value_of(own, *id)?;
            for linked in self.value_of(def, *id)?.ids() {
                let theirs = self.value_of(other, *linked)?;
                if theirs != Value::Null && theirs != company {
                    let named = "은(는) 다른 회사의 것입니다.";
                    return Err(self.misfit(
                        def,
                        *id,
                        *linked,
                        named,
                        "다른 회사의 것이 있습니다.",
                    )?);
                }
            }
        }
        Ok(())
    }

    pub(super) fn check_limit(&mut self, model: &ModelDef, field: FieldNo, ids: &[i64]) -> Res<()> {
        let def = self.reg.def(field)?;
        let Some(limit) = &def.limit else {
            return Ok(());
        };
        let target = self.reg.target_of(def)?;
        for id in ids {
            let linked = self.value_of(def, *id)?;
            if linked.ids().is_empty() {
                continue;
            }
            let plan = self.compile(target, limit, This::Record(model.no, *id))?;
            for linked in linked.ids() {
                if !self.meets(&plan, *linked)? {
                    let named = "은(는) 여기에서 고를 수 없습니다.";
                    let unnamed = "여기에서 고를 수 없는 것이 있습니다.";
                    return Err(self.misfit(def, *id, *linked, named, unnamed)?);
                }
            }
        }
        Ok(())
    }

    /// Refuses a record that `def` of `owner` leads to, without its name if the user may not know it.
    fn misfit(
        &mut self,
        def: &FieldDef,
        owner: i64,
        linked: i64,
        named: &str,
        unnamed: &str,
    ) -> Res<Error> {
        let label = def.label.as_str();
        Ok(Error::Invalid(if self.may_name(def, owner, linked)? {
            let title = self.title(self.reg.target_of(def)?, linked)?;
            format!("'{label}'의 '{title}'{named}")
        } else {
            format!("'{label}'에 {unnamed}")
        }))
    }
}

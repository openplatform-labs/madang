use super::Tx;
use super::compile::This;
use super::read::once;
use crate::def::action::{Action, Outcome};
use crate::def::registry::ModelDef;
use crate::def::rules::Access;
use crate::def::spec::BatchFn;
use crate::vals::Vals;
use mbase::{Error, Res};

impl<'a> Tx<'a> {
    /// The actions that the user can run on this record now.
    pub fn actions(&mut self, model: &str, id: i64) -> Res<Vec<&'a Action>> {
        let model = self.reg.model(model)?;
        self.check_records(model.no, &[id], Access::Read)?;
        let mut found = Vec::new();
        for action in &model.actions {
            if self.may_run(model, action, id)? {
                found.push(action);
            }
        }
        Ok(found)
    }

    /// Whether the user can run this action on some records at least. `actions` tells it for one record.
    pub fn may_use(&mut self, model: &str, action: &str) -> Res<bool> {
        let model = self.reg.model(model)?;
        let action = named(model, action)?;
        Ok(self.is_allowed(action)? && self.may_no(model.no, needed(action))?)
    }

    fn may_run(&mut self, model: &ModelDef, action: &Action, id: i64) -> Res<bool> {
        if !self.is_allowed(action)? || !self.may_record(&model.name, id, needed(action))? {
            return Ok(false);
        }
        self.is_offered(model, action, id)
    }

    fn is_allowed(&mut self, action: &Action) -> Res<bool> {
        if self.sudo || action.groups.is_empty() {
            return Ok(true);
        }
        for group in &action.groups {
            if self.has_group(group)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The condition is the program's own, so it may look at fields that the user can't see.
    fn is_offered(&mut self, model: &ModelDef, action: &Action, id: i64) -> Res<bool> {
        self.sudo(|tx| {
            let plan = tx.compile(model.no, &action.when, This::None)?;
            tx.meets(&plan, id)
        })
    }

    /// Runs an action after checking everything that `actions` checks.
    pub fn run_action(
        &mut self,
        model: &str,
        name: &str,
        ids: &[i64],
        args: &Vals,
    ) -> Res<Outcome> {
        let model = self.reg.model(model)?;
        let action = named(model, name)?;
        if !self.is_allowed(action)? {
            return Err(Error::Access(format!(
                "'{}'을(를) 할 권한이 없습니다.",
                action.label
            )));
        }
        // A list that names a record twice must not bill it twice.
        let ids = &once(ids);
        self.op(|tx| {
            for id in ids {
                if !tx.has_row(model.no, *id)? {
                    return Err(super::change::no_record(model, *id));
                }
            }
            tx.check_records(model.no, ids, Access::Read)?;
            // Before the right to change it, which may end with the state: somebody else was quicker, and that is no
            // question of rights.
            for id in ids {
                if !tx.is_offered(model, action, *id)? {
                    return Err(Error::Invalid(format!(
                        "'{}'은(는) 지금 상태에서 '{}'을(를) 할 수 없습니다.",
                        tx.title(model.no, *id)?,
                        action.label
                    )));
                }
            }
            tx.check_records(model.no, ids, needed(action))?;
            let outer = std::mem::replace(&mut tx.args, args.clone());
            let outcome = tx.run_with_steps(model, action, ids, args);
            tx.args = outer;
            outcome
        })
    }

    /// The arguments of the action that runs now, for what other modules do before and after it. Nothing if none runs.
    pub fn args(&self) -> Vals {
        self.args.clone()
    }

    fn run_with_steps(
        &mut self,
        model: &ModelDef,
        action: &Action,
        ids: &[i64],
        args: &Vals,
    ) -> Res<Outcome> {
        self.run_steps(&model.before, action, ids)?;
        let before = self.sudo;
        self.sudo |= action.sudo;
        let outcome = self.call_press(action.run, ids, args);
        self.sudo = before;
        let outcome = outcome?;
        self.run_steps(&model.after, action, ids)?;
        Ok(outcome)
    }

    /// What other modules do around an action is their own work, so the user needs no rights for it.
    fn run_steps(&mut self, steps: &[(String, BatchFn)], action: &Action, ids: &[i64]) -> Res<()> {
        for (name, run) in steps {
            if *name == action.name {
                self.sudo(|tx| run(tx, ids))?;
            }
        }
        Ok(())
    }
}

fn named<'m>(model: &'m ModelDef, action: &str) -> Res<&'m Action> {
    let found = model.action(action);
    found.ok_or_else(|| Error::Bug(format!("{} has no action {action}", model.name)))
}

fn needed(action: &Action) -> Access {
    if action.read_only {
        Access::Read
    } else {
        Access::Update
    }
}

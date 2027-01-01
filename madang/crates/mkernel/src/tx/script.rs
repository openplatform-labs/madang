//! Calls what modules have declared, a function or a script, and counts what scripts do.

use super::Tx;
use super::search::Query;
use crate::def::action::Outcome;
use crate::def::registry::CheckRule;
use crate::def::script::{Batch, Given, Press, Start, Take};
use crate::vals::Vals;
use crate::value::Value;
use mbase::{Error, Res};
use std::collections::BTreeSet;

/// What the scripts of one transaction may do in all, since everybody else waits for it.
const MOST_STEPS: usize = 20_000;
const MOST_CALLS: usize = 128;
const MOST_BYTES: usize = 1024 * 1024;
/// How many records one search of a script may look at.
const MOST_ROWS: usize = 10_000;

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Spent {
    steps: usize,
    calls: usize,
    bytes: usize,
    /// Whether the limits count for the program itself too.
    is_measured: bool,
    is_over: bool,
}

impl Tx<'_> {
    pub(super) fn call_batch(&mut self, call: Batch, ids: &[i64]) -> Res<()> {
        match call {
            Batch::Function(run) => run(self, ids),
            Batch::Script(no) => self.call_script(no, ids, &Vals::new()).map(|_| ()),
            Batch::Joint(no) => self.call_joint(no, ids),
            Batch::Rules(no) => self.check_rules_of(no, ids),
            Batch::Signed(no) => self.sign_rules_of(no, ids),
        }
    }

    /// Whoever writes the link may see less than it leads to, so it is read without rules. `admit` itself asks who it is.
    fn call_joint(&mut self, no: usize, ids: &[i64]) -> Res<()> {
        let Some(joint) = self.reg.joints.get(no) else {
            return Err(Error::Bug(format!("there is no joint {no}")));
        };
        let mut wanted = BTreeSet::new();
        for id in ids {
            wanted.extend(self.sudo(|tx| tx.link(&joint.model, *id, &joint.link))?);
        }
        if wanted.is_empty() {
            return Ok(());
        }
        let wanted: Vec<i64> = wanted.into_iter().collect();
        (joint.admit)(self, &wanted)
    }

    pub(super) fn call_press(&mut self, call: Press, ids: &[i64], args: &Vals) -> Res<Outcome> {
        match call {
            Press::Function(run) => run(self, ids, args),
            Press::Script(no) => Ok(match self.call_script(no, ids, args)? {
                Given::Outcome(outcome) => outcome,
                _ => Outcome::Done,
            }),
        }
    }

    pub(super) fn call_take(&mut self, call: Take, parts: &Vals) -> Res<(String, i64)> {
        match call {
            Take::Function(run) => run(self, parts),
            Take::Script(no) => match self.call_script(no, &[], parts)? {
                Given::Document(model, id) => Ok((model, id)),
                _ => Err(Error::Bug(format!("script {no} has made no document"))),
            },
        }
    }

    pub(crate) fn call_start(&mut self, call: Start) -> Res<()> {
        match call {
            Start::Function(run) => run(self),
            Start::Script(no) => self.call_script(no, &[], &Vals::new()).map(|_| ()),
        }
    }

    /// With the rights of the user, so that nobody gets a default that he may not see.
    pub(super) fn call_default(&mut self, no: usize) -> Res<Value> {
        self.as_person(|tx| {
            Ok(match tx.call_script(no, &[], &Vals::new())? {
                Given::Value(value) => value,
                _ => Value::Null,
            })
        })
    }

    fn call_script(&mut self, no: usize, ids: &[i64], args: &Vals) -> Res<Given> {
        let script = self.reg.scripts.get(no);
        let script = script.ok_or_else(|| Error::Bug(format!("there is no script {no}")))?;
        (script.run)(self, script, ids, args)
    }

    /// Whether nothing is checked now, as in `sudo`.
    pub fn is_sudo(&self) -> bool {
        self.sudo
    }

    /// Notes one step of a script. Scripts of the program itself, such as at the first start, may do as many as they need.
    pub fn count_step(&mut self) -> Res<()> {
        self.spent.steps = self.spent.steps.saturating_add(1);
        self.spare(self.spent.steps, MOST_STEPS)
    }

    /// Notes a write, a search or another larger work of a script.
    pub fn count_call(&mut self) -> Res<()> {
        self.spent.calls = self.spent.calls.saturating_add(1);
        self.spare(self.spent.calls, MOST_CALLS)
    }

    /// Notes what a script has read. It is never given back, so this is more than what it really holds.
    pub fn count_bytes(&mut self, bytes: usize) -> Res<()> {
        self.spent.bytes = self.spent.bytes.saturating_add(bytes);
        self.spare(self.spent.bytes, MOST_BYTES)
    }

    /// Runs `work` with fresh limits that hold for the program itself too.
    pub(super) fn within_limits<T, F: FnOnce(&mut Self) -> Res<T>>(&mut self, work: F) -> Res<T> {
        let fresh = Spent {
            is_measured: true,
            ..Spent::default()
        };
        let before = std::mem::replace(&mut self.spent, fresh);
        let result = work(self);
        let is_over = self.spent.is_over;
        self.spent = Spent { is_over, ..before };
        result
    }

    /// Whether the last `within_limits` came to its limit.
    pub(super) fn is_over(&self) -> bool {
        self.spent.is_over
    }

    fn spare(&mut self, spent: usize, most: usize) -> Res<()> {
        if spent > most && (self.channel.is_some() || self.spent.is_measured) {
            self.spent.is_over = true;
            return Err(Error::Invalid(
                "모듈의 규칙이 한 번에 할 수 있는 일의 한도를 넘었습니다. 문서를 나누어 처리하십시오.".to_string(),
            ));
        }
        Ok(())
    }

    /// `page` for a script, which must not look through everything while others wait.
    pub fn page_of_few(&mut self, model: &str, query: &Query) -> Res<Vec<i64>> {
        let before = self.most_rows.replace(MOST_ROWS);
        let found = self.page(model, query);
        self.most_rows = before;
        found
    }

    /// Refuses a record in a relation that `Field::limit_to` leaves out by now. The check before a commit only looks at
    /// what has changed.
    pub fn recheck_limit(&mut self, model: &str, id: i64, field: &str) -> Res<()> {
        let model = self.reg.model(model)?;
        let field = self.reg.named(model, field)?;
        for check in &model.checks {
            if let Some(CheckRule::Limit(limited)) = self.reg.checks.get(*check).map(|it| &it.rule)
                && *limited == field
            {
                self.sudo(|tx| tx.check_limit(model, field, &[id]))?;
            }
        }
        Ok(())
    }
}

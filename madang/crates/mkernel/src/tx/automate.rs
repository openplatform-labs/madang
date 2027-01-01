//! Carries out the rules that people have made for the changes of records, see `Automation`. It happens once, after the
//! history of all that was done is written. What the rules themselves do is not looked at again, so none can lead to
//! another. Each is a piece of its own: if it fails, what the person has done stays, and the rule says what is wrong.

use super::Tx;
use super::history::of_record;
use crate::def::automation::Automation;
use crate::def::registry::{FieldNo, ModelNo};
use crate::domain::field;
use crate::vals;
use crate::value::Value;
use mbase::platform::log;
use mbase::{Error, Res};
use std::collections::BTreeSet;

const ACTIVITY: &str = "mail.activity";
/// For one project, or whatever they belong to.
const MAX_RULES: usize = 20;
/// In characters. Everybody who reads the history reads the name.
const MAX_NAME: usize = 60;
const MAX_WHAT: usize = 200;
const MAX_DAYS: i64 = 365;
/// In one line of a history. The others are counted.
const MAX_NAMES: usize = 5;

/// A record with its tracked fields that are others now.
#[derive(Debug, Clone)]
pub(super) struct Moved {
    pub model: ModelNo,
    pub id: i64,
    pub fields: Vec<FieldNo>,
}

impl Tx<'_> {
    /// Only for what somebody has done: neither a start nor first records set a rule off.
    pub(super) fn automate(&mut self, moved: &[Moved]) -> Res<()> {
        if self.is_program() {
            return Ok(());
        }
        self.is_automatic = true;
        let result = self.automate_each(moved);
        self.is_automatic = false;
        result
    }

    fn automate_each(&mut self, moved: &[Moved]) -> Res<()> {
        for it in moved {
            let name = &self.reg.model_def(it.model)?.name;
            for automation in &self.reg.automations {
                if automation.model == *name && automation.is_on {
                    self.run_rules(automation, it)?;
                }
            }
        }
        Ok(())
    }

    fn run_rules(&mut self, automation: &Automation, moved: &Moved) -> Res<()> {
        let found = self.alone(|tx| tx.rules_for(automation, moved))?;
        for rule in found.unwrap_or_default() {
            let problem = match self.alone(|tx| tx.carry_out(automation, rule, moved.id))? {
                Ok(problem) => problem,
                Err(text) => text,
            };
            // A rule that can't even say so is in the log.
            let noted = self.alone(|tx| tx.note_problem(automation, rule, moved.id, &problem))?;
            drop(noted);
        }
        Ok(())
    }

    /// Does all of it or nothing, and gives what was wrong in words. Only what the files or the database refuse ends the
    /// transaction.
    fn alone<T, F: FnOnce(&mut Self) -> Res<T>>(&mut self, work: F) -> Res<Result<T, String>> {
        match self.attempt(|tx| tx.sudo(work)) {
            Ok(value) => Ok(Ok(value)),
            Err(Error::Storage(text)) => Err(Error::Storage(text)),
            Err(error) => {
                if matches!(error, Error::Bug(_) | Error::Overflow) {
                    log("error", &format!("a rule has failed: {error}"));
                }
                Ok(Err(error.user_message()))
            }
        }
    }

    /// Those that wait for just this.
    fn rules_for(&mut self, automation: &Automation, moved: &Moved) -> Res<Vec<i64>> {
        let Some(scope) = self.link(&automation.model, moved.id, &automation.scope)? else {
            return Ok(Vec::new());
        };
        let here = field(Automation::SCOPE)
            .eq(scope)
            .and(field("is_on").eq(true));
        let mut changed = Vec::new();
        for no in &moved.fields {
            let def = self.reg.def(*no)?;
            if automation.watches.contains(&def.name) {
                changed.push(def.name.as_str());
            }
        }
        let mut found = Vec::new();
        for rule in self.search(&automation.rules, here)? {
            let cause = self.text(&automation.rules, rule, "cause")?;
            if !changed.contains(&cause.as_str()) {
                continue;
            }
            let value = Automation::value_field(&cause);
            let is_due = if self.reg.model(&automation.rules)?.has_field(&value) {
                let wanted = self.text(&automation.rules, rule, &value)?;
                self.text(&automation.model, moved.id, &cause)? == wanted
            } else {
                true
            };
            if is_due {
                found.push(rule);
            }
        }
        found.sort_unstable();
        Ok(found)
    }

    /// Gives what is left to put right, or nothing.
    fn carry_out(&mut self, automation: &Automation, rule: i64, id: i64) -> Res<String> {
        let (rules, model) = (automation.rules.as_str(), automation.model.as_str());
        let known = self.reg.model(model)?;
        let gives = self.text(rules, rule, "does")? == "todo";
        let mut meant = BTreeSet::new();
        for path in &automation.people {
            if self.flag(rules, rule, &Automation::person_field(path))? {
                meant.extend(self.link(model, id, path)?);
            }
        }
        meant.extend(self.link(rules, rule, "person_id")?);
        let (mut reached, mut missed) = (Vec::new(), Vec::new());
        for user in &meant {
            match self.can_do(known, id, *user)? {
                true => reached.push(*user),
                false => missed.push(*user),
            }
        }
        if !gives && self.flag(rules, rule, "to_followers")? {
            // Who follows and has lost the record hears nothing. That is no mistake of the rule.
            for (user, _) in self.followers(model, id)? {
                if !reached.contains(&user) {
                    reached.push(user);
                }
            }
        }
        if gives {
            self.give_all(automation, rule, id, &reached)?;
        } else {
            self.tell_all(automation, rule, id, reached)?;
        }
        if missed.is_empty() {
            return Ok(String::new());
        }
        let names = self.names_of(&missed)?;
        Ok(format!(
            "{names}에게는 보내지 않았습니다. 이 문서를 볼 수 없거나 사용하지 않는 계정입니다."
        ))
    }

    /// Nobody hears of what they have done themselves.
    fn tell_all(
        &mut self,
        automation: &Automation,
        rule: i64,
        id: i64,
        users: Vec<i64>,
    ) -> Res<()> {
        let mut users = users;
        users.retain(|user| *user != self.uid);
        if users.is_empty() {
            return Ok(());
        }
        let names = self.names_of(&users)?;
        let entry = self.log_rule(automation, rule, id, &format!("{names}에게 알림"))?;
        for user in users {
            self.tell(user, &automation.model, id, "log", entry)?;
        }
        Ok(())
    }

    /// Who has it to do already doesn't get it twice.
    fn give_all(&mut self, automation: &Automation, rule: i64, id: i64, users: &[i64]) -> Res<()> {
        let (rules, model) = (automation.rules.as_str(), automation.model.as_str());
        let what = self.text(rules, rule, "what")?;
        let days = i32::try_from(self.int(rules, rule, "days")?).map_err(|_| Error::Overflow)?;
        let due = self.today().add_days(days)?;
        // The one who has set it off may be the one who is to be looked after, and mustn't drop it.
        let author = self.link(rules, rule, "author_id")?.unwrap_or(self.uid);
        let same = of_record(self.reg.model(model)?, id)
            .and(field("state").eq("open"))
            .and(field("what").eq(what.as_str()));
        let mut given = Vec::new();
        for user in users {
            let open = same.clone().and(field("user_id").eq(*user));
            if self.find(ACTIVITY, open)?.is_some() {
                continue;
            }
            let vals = vals! {
                "model" => model,
                "res_id" => id,
                "what" => what.as_str(),
                "due" => due,
                "user_id" => *user,
                "author_id" => author,
            };
            let activity = self.create(ACTIVITY, vals)?;
            self.tell(*user, model, id, "given", activity)?;
            given.push(*user);
        }
        if given.is_empty() {
            return Ok(());
        }
        let names = self.names_of(&given)?;
        let did = format!("{names}에게 할 일 맡김: {what}");
        self.log_rule(automation, rule, id, &did)?;
        Ok(())
    }

    /// Beside whoever has made the change stands the rule: its name in the first line, and then what it did.
    fn log_rule(&mut self, automation: &Automation, rule: i64, id: i64, did: &str) -> Res<i64> {
        let name = self.text(&automation.rules, rule, "name")?;
        let body = format!("{name}\n{did}");
        self.add_entry(&automation.model, id, "rule", vals! { "body" => body })
    }

    fn names_of(&mut self, users: &[i64]) -> Res<String> {
        let mut names = Vec::new();
        for user in users.iter().take(MAX_NAMES) {
            names.push(self.label("res.users", *user)?);
        }
        let mut text = names.join(", ");
        let more = users.len().saturating_sub(names.len());
        if more > 0 {
            text.push_str(&format!(" 외 {more}명"));
        }
        Ok(text)
    }

    /// The last one stays until the rule works again.
    fn note_problem(
        &mut self,
        automation: &Automation,
        rule: i64,
        id: i64,
        problem: &str,
    ) -> Res<()> {
        let rules = automation.rules.as_str();
        if problem.is_empty() && self.text(rules, rule, "problem")?.is_empty() {
            return Ok(());
        }
        let vals = if problem.is_empty() {
            vals! { "problem" => "", "problem_on" => Value::Null, "failed_id" => Value::Null }
        } else {
            vals! { "problem" => problem, "problem_on" => self.today(), "failed_id" => id }
        };
        self.write(rules, &[rule], vals)
    }

    /// What a rule gives to do is given in the name of its author. So whoever changes it puts their own name there,
    /// and can't have another say what they want.
    pub(super) fn sign_rules_of(&mut self, no: usize, ids: &[i64]) -> Res<()> {
        let Some(automation) = self.reg.automations.get(no) else {
            return Err(Error::Bug(format!("there is no automation {no}")));
        };
        if self.is_program() || self.is_automatic {
            return Ok(());
        }
        let user = self.uid;
        for id in ids {
            if self.sudo(|tx| tx.link(&automation.rules, *id, "author_id"))? != Some(user) {
                self.sudo(|tx| tx.set(&automation.rules, *id, "author_id", user))?;
            }
        }
        Ok(())
    }

    /// Before a rule is kept.
    pub(super) fn check_rules_of(&mut self, no: usize, ids: &[i64]) -> Res<()> {
        let Some(automation) = self.reg.automations.get(no) else {
            return Err(Error::Bug(format!("there is no automation {no}")));
        };
        for id in ids {
            self.sudo(|tx| tx.check_rule(automation, *id))?;
        }
        Ok(())
    }

    fn check_rule(&mut self, automation: &Automation, rule: i64) -> Res<()> {
        let rules = automation.rules.as_str();
        let wrong = |text: String| Err(Error::Invalid(text));
        let label = |name: &str| -> Res<String> { Ok(self.reg.field(rules, name)?.label.clone()) };
        let (name_label, what_label) = (label("name")?, label("what")?);
        let days_label = label("days")?;
        if !is_line(&self.text(rules, rule, "name")?, MAX_NAME) {
            return wrong(format!(
                "'{name_label}'은(는) {MAX_NAME}자까지의 한 줄로 적으십시오."
            ));
        }
        let value = Automation::value_field(&self.text(rules, rule, "cause")?);
        if self.reg.model(rules)?.has_field(&value) && self.text(rules, rule, &value)?.is_empty() {
            let label = &self.reg.field(rules, &value)?.label;
            return wrong(format!("'{label}'을(를) 고르십시오."));
        }
        let gives = self.text(rules, rule, "does")? == "todo";
        let mut is_for_somebody = self.link(rules, rule, "person_id")?.is_some();
        for path in &automation.people {
            is_for_somebody |= self.flag(rules, rule, &Automation::person_field(path))?;
        }
        is_for_somebody |= !gives && self.flag(rules, rule, "to_followers")?;
        if !is_for_somebody {
            return wrong("누구에게 할지 한 사람 이상 정하십시오.".to_string());
        }
        if gives {
            if !is_line(&self.text(rules, rule, "what")?, MAX_WHAT) {
                return wrong(format!(
                    "'{what_label}'은(는) {MAX_WHAT}자까지의 한 줄로 적으십시오."
                ));
            }
            if !(0..=MAX_DAYS).contains(&self.int(rules, rule, "days")?) {
                return wrong(format!("'{days_label}'은(는) 0부터 {MAX_DAYS}까지입니다."));
            }
        }
        let scope = self.link(rules, rule, Automation::SCOPE)?;
        let beside = self.count(rules, field(Automation::SCOPE).eq(scope))?;
        if beside > MAX_RULES {
            return wrong(format!("규칙은 {MAX_RULES}개까지 만들 수 있습니다."));
        }
        Ok(())
    }
}

fn is_line(text: &str, most: usize) -> bool {
    !text.trim().is_empty() && text.chars().count() <= most && !text.chars().any(char::is_control)
}

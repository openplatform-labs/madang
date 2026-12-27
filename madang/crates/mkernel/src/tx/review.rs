//! Looks at the old records with the eyes of a module file that has changed since the last start. What the kernel checks
//! otherwise is only what somebody writes.

use super::{Mode, Tx};
use crate::def::field::DefaultSpec;
use crate::def::kind::Kind;
use crate::def::registry::{CheckRule, FieldDef, FieldNo, ModelDef};
use crate::def::script::{Batch, Duty, Source};
use crate::domain::field;
use crate::store::Undo;
use crate::value::Value;
use mbase::{Error, Res};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// How many changed values the log shows for each field.
const SHOWN: usize = 5;

/// What this start has to look at.
#[derive(Default)]
pub(crate) struct Review {
    /// The files that aren't those of the last start.
    changed: Vec<Source>,
    /// Those of them that the ledger knows. What is wrong with the records of the others is not the fault of a new version.
    known: BTreeSet<String>,
}

/// One thing that the administrator should know of a start.
#[derive(Debug, Clone, Default)]
pub struct Note {
    pub text: String,
    /// What the count is of, the same in every start. Empty if nothing is counted.
    pub key: String,
    pub count: usize,
    /// Some of the changed values. They are not for the log, which more people may read.
    pub some: Vec<String>,
}

impl From<String> for Note {
    fn from(text: String) -> Note {
        Note {
            text,
            ..Note::default()
        }
    }
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.text)?;
        if !self.some.is_empty() {
            write!(f, " {}", self.some.join(", "))?;
        }
        Ok(())
    }
}

/// New fields that scripts fill, with the records from before.
pub(crate) type Later = Vec<(FieldNo, Vec<i64>)>;

impl Source {
    fn has_made(&self, model: &ModelDef, def: &FieldDef) -> bool {
        let named = |(owner, name): &(String, String)| *owner == model.name && *name == def.name;
        self.models.contains(&model.name) || self.fields.iter().any(named)
    }
}

impl Review {
    fn owns(&self, model: &ModelDef, def: &FieldDef) -> bool {
        self.changed
            .iter()
            .any(|source| source.has_made(model, def))
    }

    fn has(&self, module: &str) -> bool {
        self.changed.iter().any(|source| source.name == module)
    }
}

fn stamp(module: &str) -> String {
    format!("module/{module}")
}

impl Tx<'_> {
    /// Compares the files with what the last start has noted.
    pub(crate) fn changed_sources(&mut self) -> Res<Review> {
        let mut review = Review::default();
        for source in &self.reg.sources {
            let noted = self.setting(&stamp(&source.name))?;
            if noted.is_some() {
                review.known.insert(source.name.clone());
            }
            if noted.as_ref() != Some(&source.sum) {
                review.changed.push(source.clone());
            }
        }
        Ok(review)
    }

    pub(crate) fn note_sources(&mut self) -> Res<()> {
        for noted in self.search("ir.setting", field("key").starts_with("module/"))? {
            let key = self.text("ir.setting", noted, "key")?;
            if !self.reg.sources.iter().any(|it| stamp(&it.name) == key) {
                self.delete("ir.setting", &[noted])?;
            }
        }
        for source in &self.reg.sources {
            let key = stamp(&source.name);
            if self.setting(&key)?.as_ref() != Some(&source.sum) {
                self.set_setting(&key, &source.sum)?;
            }
        }
        Ok(())
    }

    /// Fills what scripts fill, computes anew what a new version computes otherwise, and checks the old records. What may
    /// not go on is one error with a line for each kind of thing. The rest goes to `news`.
    pub(crate) fn review(
        &mut self,
        review: &Review,
        later: Later,
        news: &mut Vec<Note>,
    ) -> Res<()> {
        let waiting = std::mem::take(&mut self.work.checks);
        let mut added = BTreeSet::new();
        for (field, ids) in later {
            added.insert(field);
            self.fill(field, &ids)?;
        }
        self.recompute()?;
        let mut bad = Vec::new();
        self.compute_anew(review, &added, &mut bad, news)?;
        let caused = std::mem::replace(&mut self.work.checks, waiting);
        self.look_at_values(review, &mut bad, news)?;
        self.look_at_rules(review, caused, &mut bad, news)?;
        self.look_for_remains(review, news)?;
        self.drop_reactions();
        if bad.is_empty() {
            return Ok(());
        }
        if review
            .changed
            .iter()
            .any(|it| review.known.contains(&it.name))
        {
            let head = "새 버전의 모듈이 있던 자료와 맞지 않아 시작하지 않습니다.";
            return Err(Error::Invalid(format!("{head}\n{}", bad.join("\n"))));
        }
        news.extend(bad.into_iter().map(Note::from));
        Ok(())
    }

    /// What a module does when something happens is not for what has happened before.
    pub(super) fn drop_reactions(&mut self) {
        let hooks = &self.reg.hooks;
        self.work.hooks.retain(|hook, _| {
            let run = hooks.get(*hook).map(|hook| hook.run);
            !matches!(run, Some(Batch::Script(_)))
        });
    }

    fn fill(&mut self, field: FieldNo, ids: &[i64]) -> Res<()> {
        let def = self.reg.def(field)?;
        if def.compute.is_some() {
            for id in ids {
                self.compute_one(def, *id)
                    .map_err(|error| self.no_value(def, *id, error))?;
            }
        } else if let (Some(DefaultSpec::Script(no)), Some(first)) = (&def.default, ids.first()) {
            let value = self.call_default(*no);
            let value = value.map_err(|error| self.no_value(def, *first, error))?;
            let value = def.kind.accept(value)?;
            for id in ids {
                self.put(def, *id, value.clone())?;
            }
        }
        Ok(())
    }

    fn no_value(&self, def: &FieldDef, id: i64, error: Error) -> Error {
        let why = error.user_message();
        let name = self.reg.full_name(def);
        Error::Invalid(format!("{name}의 값을 #{id}에서 구하지 못했습니다: {why}"))
    }

    /// As it would be after a change of this record alone, so within the same limits.
    fn compute_one(&mut self, def: &FieldDef, id: i64) -> Res<()> {
        self.mark(def.no, &[id])?;
        // A value that somebody has typed doesn't follow what it was once computed from.
        let mut typed = Vec::new();
        for field in self.work.todo.keys() {
            if *field != def.no && self.reg.def(*field)?.writable {
                typed.push(*field);
            }
        }
        for field in typed {
            self.work.todo.remove(&field);
        }
        self.work.doubts.clear();
        self.within_limits(|tx| tx.recompute())
    }

    fn compute_anew(
        &mut self,
        review: &Review,
        added: &BTreeSet<FieldNo>,
        bad: &mut Vec<String>,
        news: &mut Vec<Note>,
    ) -> Res<()> {
        let start = self.undo.len();
        for def in &self.reg.fields {
            let model = self.reg.model_def(def.model)?;
            let is_due = def.stored && def.compute.is_some() && !def.writable;
            let mut changed = review.changed.iter();
            let is_known =
                changed.any(|it| review.known.contains(&it.name) && it.has_made(model, def));
            if !is_due || !is_known || added.contains(&def.no) {
                continue;
            }
            for id in self.store.table(def.model)?.rows.ids() {
                if let Err(error) = self.compute_one(def, id) {
                    bad.push(self.no_value(def, id, error).user_message());
                    // Nothing can be said of what depends on it.
                    return Ok(());
                }
            }
        }
        let mut before: BTreeMap<(FieldNo, i64), Value> = BTreeMap::new();
        for change in self.undo.iter().skip(start) {
            if let Undo::Set { field, id, old } = change {
                before.entry((*field, *id)).or_insert(old.clone());
            }
        }
        let mut told: BTreeMap<FieldNo, (usize, Vec<String>)> = BTreeMap::new();
        for ((field, id), old) in before {
            let def = self.reg.def(field)?;
            let new = self.ready(def, id)?.value();
            if new == old || added.contains(&field) {
                continue;
            }
            let (count, some) = told.entry(field).or_default();
            *count = count.saturating_add(1);
            if some.len() < SHOWN {
                // Whoever changes modules need not be one of those who may see it.
                some.push(if def.groups.is_some() {
                    format!("#{id}")
                } else {
                    let (old, new) = (self.shown(def, &old)?, self.shown(def, &new)?);
                    format!("#{id} {old} → {new}")
                });
            }
        }
        for (field, (count, some)) in told {
            let what = self.called(self.reg.def(field)?)?;
            news.push(Note {
                text: format!("{what}: {count}건을 다시 셈했습니다."),
                key: format!("computed {what}"),
                count,
                some,
            });
        }
        Ok(())
    }

    /// What no field of the program would take any more.
    fn look_at_values(
        &mut self,
        review: &Review,
        bad: &mut Vec<String>,
        news: &mut Vec<Note>,
    ) -> Res<()> {
        if review.changed.is_empty() {
            return Ok(());
        }
        for def in &self.reg.fields {
            let model = self.reg.model_def(def.model)?;
            let is_own = review.owns(model, def);
            let Some(slot) = def.slot else { continue };
            let what = self.called(def)?;
            let ids = self.store.table(def.model)?.rows.ids();
            match &def.kind {
                // The option may be gone together with all that the module added to this model.
                Kind::Choice(options) => {
                    let mut gone: BTreeMap<String, usize> = BTreeMap::new();
                    for id in ids {
                        let value = self.store.table(def.model)?.value(id, slot);
                        let key = value.map_or("", |value| value.text());
                        if !key.is_empty() && !options.iter().any(|(known, _)| known == key) {
                            let count = gone.entry(key.to_string()).or_default();
                            *count = count.saturating_add(1);
                        }
                    }
                    for (key, count) in gone {
                        bad.push(format!(
                            "{what}: 없어진 선택지 '{key}'을(를) 쓰는 것이 {count}건 있습니다. 선택지를 남기십시오."
                        ));
                    }
                }
                Kind::Dec { .. } | Kind::Money { .. } if is_own => {
                    let mut count = 0_usize;
                    for id in ids {
                        let value = self.ready(def, id)?.value();
                        let fit = def.kind.accept(value.clone())?;
                        if self.rounded(def, id, fit)? != value {
                            count = count.saturating_add(1);
                        }
                    }
                    if count > 0 && matches!(def.kind, Kind::Money { .. }) {
                        news.push(Note::from(format!(
                            "{what}: 통화의 단위보다 작은 금액이 {count}건 있습니다."
                        )));
                    } else if count > 0 {
                        bad.push(format!(
                            "{what}: 줄어든 자릿수에 맞지 않는 값이 {count}건 있습니다. 자릿수를 그대로 두십시오."
                        ));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn look_at_rules(
        &mut self,
        review: &Review,
        caused: BTreeMap<usize, BTreeSet<i64>>,
        bad: &mut Vec<String>,
        news: &mut Vec<Note>,
    ) -> Res<()> {
        let mut caused = caused;
        for (place, check) in self.reg.checks.iter().enumerate() {
            let model = self.reg.model_def(check.model)?;
            let due = caused.remove(&place).unwrap_or_default();
            match &check.rule {
                CheckRule::Required(fields) => {
                    for field in fields {
                        let def = self.reg.def(*field)?;
                        if !review.owns(model, def) {
                            continue;
                        }
                        let mut count = 0_usize;
                        for id in self.store.table(model.no)?.rows.ids() {
                            if self.value_of(def, id)?.is_empty() {
                                count = count.saturating_add(1);
                            }
                        }
                        if count > 0 {
                            let what = self.called(def)?;
                            bad.push(format!(
                                "{what}: 꼭 있어야 하는 값이 없는 것이 {count}건 있습니다. 새 필드에는 default를 적고, 있던 필드는 버튼의 require로 받으십시오."
                            ));
                        }
                    }
                }
                CheckRule::Unique(unique) => {
                    let fields = model.uniques.get(*unique).map(|it| it.fields.clone());
                    let mut is_own = false;
                    for field in fields.unwrap_or_default() {
                        is_own = is_own || review.owns(model, self.reg.def(field)?);
                    }
                    if !is_own {
                        continue;
                    }
                    let (mut count, mut why) = (0_usize, String::new());
                    for id in self.store.table(model.no)?.rows.ids() {
                        match self.check_unique(model, *unique, &[id]) {
                            Ok(()) => {}
                            Err(Error::Invalid(text)) => {
                                count = count.saturating_add(1);
                                why = text;
                            }
                            Err(error) => return Err(error),
                        }
                    }
                    if count > 0 {
                        bad.push(format!(
                            "{}: 겹치는 것이 {count}건 있습니다({why}). 먼저 고치십시오.",
                            model.label
                        ));
                    }
                }
                CheckRule::Function(Batch::Script(no)) => {
                    let module = self.reg.scripts.get(*no).map(|script| &script.module);
                    let ids = if module.is_some_and(|module| review.has(module)) {
                        self.store.table(model.no)?.rows.ids()
                    } else {
                        self.existing(check.model, due)?
                    };
                    self.look_at_guard(model, *no, &ids, bad, news)?;
                }
                _ => self.work.checks.entry(place).or_default().extend(due),
            }
        }
        Ok(())
    }

    /// Old records that a guard would not let in now stay as they are.
    fn look_at_guard(
        &mut self,
        model: &ModelDef,
        script: usize,
        ids: &[i64],
        bad: &mut Vec<String>,
        news: &mut Vec<Note>,
    ) -> Res<()> {
        let mut told: BTreeMap<String, usize> = BTreeMap::new();
        for id in ids {
            let mode = std::mem::replace(&mut self.mode, Mode::Checking);
            let result =
                self.within_limits(|tx| tx.sudo(|tx| tx.call_batch(Batch::Script(script), &[*id])));
            self.mode = mode;
            match result {
                Ok(()) => {}
                Err(Error::Invalid(text)) if !self.is_over() => {
                    let count = told.entry(text).or_default();
                    *count = count.saturating_add(1);
                }
                Err(error) => {
                    let why = error.user_message();
                    bad.push(format!(
                        "{} #{id}: 지키기가 있던 문서를 다 보지 못했습니다: {why}",
                        model.label
                    ));
                    return Ok(());
                }
            }
        }
        for (text, count) in told {
            news.push(Note {
                text: format!(
                    "{}: 있던 {count}건이 지키기에 맞지 않습니다({text}). 읽을 수는 있고, 고칠 때 맞춰야 합니다.",
                    model.label
                ),
                key: format!("guard {}: {text}", model.label),
                count,
                some: Vec::new(),
            });
        }
        Ok(())
    }

    /// What a new version doesn't have any more, or has otherwise, and what the program doesn't touch.
    fn look_for_remains(&mut self, review: &Review, news: &mut Vec<Note>) -> Res<()> {
        for source in &review.changed {
            let mut names = BTreeSet::new();
            for script in self
                .reg
                .scripts
                .iter()
                .filter(|it| it.module == source.name)
            {
                if let Duty::Seed { key, .. } = &script.duty {
                    names.insert(key.clone());
                }
            }
            for group in &self.reg.groups {
                names.insert(format!("group/{}", group.code));
            }
            for start in [
                format!("{}.", source.name),
                format!("group/{}.", source.name),
            ] {
                for found in self.search("ir.xid", field("name").starts_with(&start))? {
                    let name = self.text("ir.xid", found, "name")?;
                    if names.contains(&name) {
                        continue;
                    }
                    let id = self.int("ir.xid", found, "res_id")?;
                    news.push(Note::from(match name.strip_prefix("group/") {
                        Some(code) => {
                            let users = self.count("res.users", field("group_ids").eq(id))?;
                            format!("직접 고칠 것: 그룹 {code}은(는) 새 버전에 없지만 남습니다. 든 사람 {users}명")
                        }
                        None => format!("직접 고칠 것: 처음 자료 {name}은(는) 새 버전에 없지만 남습니다."),
                    }));
                }
            }
            for sequence in &self.reg.sequences {
                let Ok(id) = self.xid(&format!("sequence/{}", sequence.code)) else {
                    continue;
                };
                let is_own = sequence.code.starts_with(&format!("{}.", source.name));
                let now = self.text("ir.sequence", id, "prefix")?;
                if is_own && now != sequence.prefix {
                    news.push(Note::from(format!(
                        "직접 고칠 것: 번호 규칙 {}은(는) 쓰던 '{now}'을(를) 이어 갑니다. 파일에는 '{}'입니다.",
                        sequence.code, sequence.prefix
                    )));
                }
            }
        }
        Ok(())
    }

    fn called(&self, def: &FieldDef) -> Res<String> {
        let model = self.reg.model_def(def.model)?;
        Ok(format!("{}의 '{}'", model.label, def.label))
    }
}

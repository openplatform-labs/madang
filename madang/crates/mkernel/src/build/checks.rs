//! The checks before a commit, and the declarations that are only checked and not linked: rules, actions, groups.

use super::Linker;
use super::computes::way_back;
use super::domains::{Place, asked_models, check, paths, this_names};
use super::triggers::Due;
use crate::def::field::DefaultSpec;
use crate::def::kind::Kind;
use crate::def::registry::{CheckDef, CheckRule, FieldNo, ModelNo};
use crate::def::rules::{Access, numbered};
use crate::domain::{Domain, Operand};
use mbase::{Date, Res};
use std::collections::{BTreeMap, BTreeSet};

impl Linker {
    pub(super) fn link_checks(&mut self) {
        for model in self.model_numbers() {
            let Ok(spec) = self.spec(model).cloned() else {
                continue;
            };
            let result = self.link_required(model);
            self.keep(&spec.name, result);
            for place in 0..spec.uniques.len() {
                let result = self.link_unique(model, place);
                self.keep(&spec.name, result);
            }
            for field in self
                .reg
                .model_def(model)
                .map_or(Vec::new(), |def| def.fields.clone())
            {
                let result = self.link_relation_checks(model, field);
                self.keep(&spec.name, result);
            }
            for (deps, run) in &spec.constraints {
                let paths: Res<Vec<Vec<FieldNo>>> =
                    deps.iter().map(|dep| self.reg.walk(model, dep)).collect();
                let result =
                    paths.and_then(|paths| self.add_check(model, CheckRule::Function(*run), paths));
                self.keep(&spec.name, result);
            }
        }
        self.link_arrivals();
    }

    fn add_check(&mut self, model: ModelNo, rule: CheckRule, paths: Vec<Vec<FieldNo>>) -> Res<()> {
        let no = self.reg.checks.len();
        self.reg.checks.push(CheckDef { model, rule });
        if let Some(model) = self.reg.models.get_mut(model.0) {
            model.checks.push(no);
        }
        for path in paths {
            self.cover(Due::Check(no), &[], &path, 0, &mut BTreeSet::new())?;
        }
        Ok(())
    }

    fn link_required(&mut self, model: ModelNo) -> Res<()> {
        let mut required = Vec::new();
        for field in &self.reg.model_def(model)?.fields {
            let def = self.reg.def(*field)?;
            // The model that a shown field belongs to checks it itself.
            if def.required && !def.is_alias() {
                required.push(*field);
            }
        }
        if required.is_empty() {
            return Ok(());
        }
        let paths = required.iter().map(|field| vec![*field]).collect();
        self.add_check(model, CheckRule::Required(required), paths)
    }

    fn link_unique(&mut self, model: ModelNo, place: usize) -> Res<()> {
        let Some(unique) = self.reg.model_def(model)?.uniques.get(place) else {
            return Ok(());
        };
        let when = unique.when.clone();
        let mut covered: Vec<Vec<FieldNo>> =
            unique.fields.iter().map(|field| vec![*field]).collect();
        self.check_domain(Place { model, this: None }, &when)?;
        covered.extend(paths(&self.reg, model, &when)?);
        self.add_check(model, CheckRule::Unique(place), covered)
    }

    fn link_relation_checks(&mut self, model: ModelNo, field: FieldNo) -> Res<()> {
        let def = self.reg.def(field)?.clone();
        if def.is_alias() {
            return Ok(());
        }
        let name = self.reg.full_name(&def);
        if def.check_company {
            let target = self.reg.target_of(&def)?;
            let own = self.reg.model_def(model)?.company;
            let other = self.reg.model_def(target)?.company;
            match (own, other) {
                (Some(own), Some(other)) => {
                    let own_path = self.reg.walk(model, &self.reg.def(own)?.name)?;
                    let mut other_path = vec![field];
                    other_path.extend(self.reg.walk(target, &self.reg.def(other)?.name)?);
                    self.add_check(model, CheckRule::Company(field), vec![own_path, other_path])?;
                }
                _ => self.problem(
                    &name,
                    "check_company는 양쪽 모델에 company_id가 있어야 합니다.",
                ),
            }
        }
        if let Some(limit) = &def.limit {
            let target = self.reg.target_of(&def)?;
            let place = Place {
                model: target,
                this: Some(model),
            };
            self.check_domain(place, limit)?;
            let mut paths = vec![vec![field]];
            for this in this_names(limit) {
                paths.push(self.reg.walk(model, &this)?);
            }
            self.add_check(model, CheckRule::Limit(field), paths)?;
        }
        Ok(())
    }

    fn check_domain(&self, place: Place, domain: &Domain) -> Res<()> {
        check(&self.reg, place, domain)
    }

    pub(super) fn check_rules(&mut self) {
        let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for group in self.reg.groups.clone() {
            for implied in &group.implies {
                if !groups.contains_key(implied) {
                    self.problem(
                        &group.code,
                        &format!("{implied} 그룹이 먼저 있어야 합니다."),
                    );
                }
            }
            if groups.insert(group.code.clone(), group.implies).is_some() {
                self.problem(&group.code, "그룹을 두 번 선언했습니다.");
            }
        }
        for rule in self.reg.rules.values().cloned().collect::<Vec<_>>() {
            if let Some(group) = rule.group.filter(|group| !groups.contains_key(group)) {
                self.problem(&rule.key, &format!("{group} 그룹이 없습니다."));
            }
            let known = |letter: char| Access::ALL.iter().any(|access| access.letter() == letter);
            if rule.letters.is_empty() || !rule.letters.chars().all(known) {
                self.problem(&rule.key, "권한은 c, r, u, d로 씁니다.");
            }
            if self.reg.is_closed(&rule.model) {
                self.problem(&rule.key, "닫힌 모델에는 권한을 줄 수 없습니다.");
            }
            if let Some(model) = self.reg.names.get(&rule.model).copied() {
                let result = self.check_domain(Place { model, this: None }, &rule.domain);
                self.keep(&rule.key, result);
            }
        }
        self.refuse_rule_circles();
        self.check_sequences();
        for model in self.model_numbers() {
            self.check_actions(model, &groups);
        }
        for field in self.field_numbers() {
            self.check_field(field, &groups);
        }
    }

    /// The right to a record may follow from the right to another one, but not in a circle.
    fn refuse_rule_circles(&mut self) {
        let mut next: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); self.reg.models.len()];
        for model in &self.reg.models {
            let mut asked: Vec<ModelNo> = model
                .delegates
                .iter()
                .filter_map(|link| self.reg.def(*link).ok().and_then(|link| link.target))
                .collect();
            for rule in self.reg.rules.values() {
                if rule.model == model.name {
                    asked.extend(
                        asked_models(&self.reg, model.no, &rule.domain).unwrap_or_default(),
                    );
                }
            }
            if let Some(next) = next.get_mut(model.no.0) {
                next.extend(asked.iter().map(|model| model.0));
            }
        }
        for start in 0..next.len() {
            let names: Vec<String> = way_back(&next, start)
                .unwrap_or_default()
                .iter()
                .filter_map(|no| self.reg.models.get(*no).map(|model| model.name.clone()))
                .collect();
            if let Some(first) = names.first() {
                let text = format!("권한이 서로를 따릅니다: {}", names.join(" → "));
                self.problem(first, &text);
            }
        }
    }

    fn check_sequences(&mut self) {
        let mut codes = BTreeSet::new();
        for sequence in self.reg.sequences.clone() {
            if !codes.insert(sequence.code.clone()) {
                self.problem(&sequence.code, "번호를 두 번 선언했습니다.");
            }
            let sample = numbered(&sequence.prefix, sequence.padding, 1, Date::EPOCH);
            self.keep(&sequence.code, sample);
        }
    }

    fn check_actions(&mut self, model: ModelNo, groups: &BTreeMap<String, Vec<String>>) {
        let Ok(def) = self.reg.model_def(model) else {
            return;
        };
        let (name, actions) = (def.name.clone(), def.actions.clone());
        let talks = def.talks.clone().into_iter();
        let talking = talks.flat_map(|talks| [talks.readers, talks.senders].concat());
        for group in def.history_groups.clone().into_iter().chain(talking) {
            if !groups.contains_key(&group) {
                self.problem(&name, &format!("{group} 그룹이 없습니다."));
            }
        }
        for action in actions {
            let place = format!("{name}/{}", action.name);
            for group in action
                .groups
                .iter()
                .filter(|group| !groups.contains_key(*group))
            {
                self.problem(&place, &format!("{group} 그룹이 없습니다."));
            }
            let result = self.check_domain(Place { model, this: None }, &action.when);
            self.keep(&place, result);
        }
    }

    fn check_field(&mut self, no: FieldNo, groups: &BTreeMap<String, Vec<String>>) {
        let Ok(def) = self.reg.def(no).cloned() else {
            return;
        };
        let name = self.reg.full_name(&def);
        for group in def
            .groups
            .iter()
            .flatten()
            .filter(|group| !groups.contains_key(*group))
        {
            self.problem(&name, &format!("{group} 그룹이 없습니다."));
        }
        let fits = match &def.default {
            Some(DefaultSpec::Is(Operand::Value(value))) => def.kind.accept(value.clone()).is_ok(),
            Some(DefaultSpec::Is(Operand::Me)) => is_link_to(&def.kind, "res.users"),
            Some(DefaultSpec::Is(Operand::MyCompany | Operand::MyCompanies)) => {
                is_link_to(&def.kind, "res.company")
            }
            Some(DefaultSpec::Is(Operand::Today)) => def.kind == Kind::Date,
            Some(DefaultSpec::Is(Operand::Now)) => def.kind == Kind::DateTime,
            Some(DefaultSpec::Is(_)) => false,
            Some(DefaultSpec::Number(code)) => {
                let mut sequences = self.reg.sequences.iter();
                def.kind.is_text() && sequences.any(|sequence| sequence.code == *code)
            }
            Some(DefaultSpec::From(_) | DefaultSpec::Script(_)) | None => true,
        };
        if !fits {
            self.problem(&name, "기본값이 필드에 맞지 않거나 없는 번호를 씁니다.");
        }
    }
}

fn is_link_to(kind: &Kind, model: &str) -> bool {
    matches!(kind, Kind::One { to } | Kind::Links { to } if to == model)
}

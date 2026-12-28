//! Compares the views with the models. Nothing stops at the first mistake.

mod form;
mod home;
mod list;
mod report;

use super::param::{Param, ParamKind};
use super::screens::Views;
use crate::form::condition::paths_of;
use crate::spot::{Spot, options, spot};
use mbase::{Error, Res};
use mkernel::{Domain, Kind, Op, Registry};
use std::collections::BTreeSet;

/// One line for each mistake, with the view that has it.
pub fn problems(registry: &Registry, views: &Views) -> Vec<String> {
    let mut check = Checker {
        registry,
        views,
        place: String::new(),
        problems: Vec::new(),
    };
    check.looks();
    for view in &views.lists {
        check.list(view);
    }
    for view in views.forms.values() {
        check.form(view);
    }
    for view in views.dialogs.values() {
        check.dialog(view);
    }
    for view in &views.reports {
        check.report(view);
    }
    check.home();
    check.problems
}

struct Checker<'a> {
    registry: &'a Registry,
    views: &'a Views,
    place: String,
    problems: Vec<String>,
}

impl<'a> Checker<'a> {
    /// What follows is about this view.
    fn at(&mut self, place: String) {
        self.place = place;
    }

    fn problem(&mut self, text: &str) {
        self.problems.push(format!("{}: {text}", self.place));
    }

    fn keep<T>(&mut self, result: Res<T>) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(Error::Bug(text)) => {
                self.problem(&text);
                None
            }
            Err(other) => {
                self.problem(&other.user_message());
                None
            }
        }
    }

    fn model(&mut self, model: &str) -> bool {
        let is_known = self.registry.has_model(model);
        if !is_known {
            self.problem(&format!("{model} 모델이 없습니다."));
        }
        is_known
    }

    fn field(&mut self, model: &str, path: &str) -> Option<Spot<'a>> {
        let registry = self.registry;
        self.keep(spot(registry, model, path))
    }

    /// Paths that may be left empty.
    fn fields_if_set(&mut self, model: &str, paths: &[&String]) {
        for path in paths.iter().filter(|path| !path.is_empty()) {
            self.field(model, path);
        }
    }

    fn number(&mut self, model: &str, path: &str) {
        if let Some(spot) = self.field(model, path)
            && !spot.field.kind.is_number()
        {
            self.problem(&format!("{path}은(는) 숫자가 아닙니다."));
        }
    }

    fn date_if_set(&mut self, model: &str, path: &str) {
        if !path.is_empty()
            && let Some(spot) = self.field(model, path)
            && !matches!(spot.field.kind, Kind::Date | Kind::DateTime)
        {
            self.problem(&format!("{path}은(는) 날짜가 아닙니다."));
        }
    }

    fn condition(&mut self, model: &str, condition: &Domain) {
        let result = self.registry.check_condition(model, condition);
        self.keep(result);
    }

    /// A condition that a form tests on values that aren't saved yet.
    fn form_condition(&mut self, model: &str, condition: &Domain) {
        self.condition(model, condition);
        if !is_for_forms(condition) {
            self.problem("폼의 조건에는 any, none, allows, child_of, parent_of를 쓸 수 없습니다.");
        }
        for path in paths_of(condition) {
            if spot(self.registry, model, &path).is_ok_and(|spot| spot.is_many) {
                self.problem(&format!(
                    "폼의 조건에는 여러 건을 지나는 {path}을(를) 쓸 수 없습니다."
                ));
            }
        }
    }

    fn order(&mut self, model: &str, order: &str) {
        if !order.is_empty() {
            let result = self.registry.check_order(model, order);
            self.keep(result);
        }
    }

    fn action(&mut self, model: &str, action: &str) {
        let result = self.registry.model(model);
        if let Some(def) = self.keep(result)
            && !def.actions.iter().any(|known| known.name == action)
        {
            self.problem(&format!("{model}에 {action} 행동이 없습니다."));
        }
    }

    fn groups(&mut self, groups: &[String]) {
        for group in groups {
            if !self.registry.has_group(group) {
                self.problem(&format!("{group} 그룹이 없습니다."));
            }
        }
    }

    fn stage(&mut self, stage: &str) {
        if !stage.is_empty() && self.views.stage(stage).is_none() {
            self.problem(&format!("{stage} 단계가 없습니다."));
        }
    }

    fn option(&mut self, spot: Spot<'_>, option: &str) {
        let is_choice = matches!(spot.field.kind, Kind::Choice(_));
        if is_choice && !options(spot.field).iter().any(|(key, _)| key == option) {
            self.problem(&format!(
                "{}에 {option} 선택지가 없습니다.",
                spot.field.name
            ));
        }
    }

    /// Names that stand in addresses and data models.
    fn unique_ids<'s, I: Iterator<Item = &'s str> + Clone>(&mut self, what: &str, ids: I) {
        self.once(what, ids.clone());
        for id in ids {
            let fits = |letter: char| {
                letter.is_ascii_lowercase() || letter.is_ascii_digit() || "_.:".contains(letter)
            };
            if id.is_empty() || !id.chars().all(fits) {
                self.problem(&format!(
                    "{what} 이름 '{id}'에는 소문자, 숫자, _ . : 만 씁니다."
                ));
            }
        }
    }

    /// Names that are keys of what the browser gets, so they can't come twice.
    fn once<'s, I: Iterator<Item = &'s str>>(&mut self, what: &str, names: I) {
        let mut seen = BTreeSet::new();
        for name in names {
            if !seen.insert(name) {
                self.problem(&format!("{what} {name}이(가) 두 번 있습니다."));
            }
        }
    }

    fn params(&mut self, params: &[Param]) {
        self.unique_ids("입력", params.iter().map(|param| param.name.as_str()));
        for param in params {
            match &param.kind {
                ParamKind::Record { model, limit } | ParamKind::Records { model, limit } => {
                    if self.model(model) {
                        self.condition(model, limit);
                    }
                }
                ParamKind::Table(columns) => {
                    let is_flat = |column: &Param| {
                        !matches!(
                            column.kind,
                            ParamKind::Table(_)
                                | ParamKind::Download
                                | ParamKind::NewPassword
                                | ParamKind::CurrentPassword
                        )
                    };
                    if !columns.iter().all(is_flat) {
                        self.problem("표 입력의 열에는 표와 파일, 비밀번호를 쓸 수 없습니다.");
                    }
                    if !(param.help.is_empty() && param.placeholder.is_empty()) {
                        self.problem(&format!(
                            "표 입력 {}에는 도움말이 보이지 않습니다. 열이나 대화상자의 note에 적으십시오.",
                            param.name
                        ));
                    }
                    self.params(columns);
                }
                _ => {}
            }
        }
    }

    fn looks(&mut self) {
        let views = self.views;
        for group in &views.stage_groups {
            self.at(format!("묶음 {}", group.key));
            self.stage(&group.stage);
            if views.stage_groups.iter().any(|it| it.key == group.stage) {
                self.problem("묶음 안에는 묶음을 둘 수 없습니다.");
            }
        }
        for ((model, action), button) in &views.buttons {
            self.at(format!("버튼 {model}/{action}"));
            self.action(model, action);
            for (condition, _) in &button.labels {
                self.condition(model, condition);
            }
            if let Some(dialog) = &button.asks {
                match views.dialogs.get(dialog) {
                    Some(view) if view.model == *model => {}
                    Some(_) => self.problem(&format!("{dialog}은(는) 다른 모델의 대화상자입니다.")),
                    None => self.problem(&format!("{dialog} 대화상자가 없습니다.")),
                }
            }
        }
        for (model, path) in &views.details {
            self.at(format!("고를 때의 설명 {model}"));
            self.field(model, path);
        }
        for ((model, field), table) in &views.tones {
            self.at(format!("색 {model}.{field}"));
            if let Some(spot) = self.field(model, field) {
                if options(spot.field).is_empty() {
                    self.problem("choice 필드가 아닙니다.");
                }
                for (option, _) in &table.tones {
                    self.option(spot, option);
                }
            }
        }
    }
}

/// Whether `crate::form::condition` can test it.
fn is_for_forms(condition: &Domain) -> bool {
    match condition {
        Domain::All | Domain::Nothing => true,
        Domain::Not(inner) | Domain::Trusted(inner) => is_for_forms(inner),
        Domain::And(parts) | Domain::Or(parts) => parts.iter().all(is_for_forms),
        Domain::Test { op, .. } => !matches!(op, Op::Under | Op::Above),
        Domain::Exists { .. } | Domain::Allowed { .. } => false,
    }
}

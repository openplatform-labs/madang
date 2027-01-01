use super::Checker;
use crate::spot::{Spot, options, target};
use crate::views::dialog::DialogView;
use crate::views::form::{FormView, Part, Related, Section, Step, Track};
use crate::views::line::Lines;
use crate::views::param::{Param, ParamKind};
use mkernel::Kind;

impl Checker<'_> {
    pub(super) fn form(&mut self, view: &FormView) {
        self.at(format!("폼 {}", view.model));
        for text in view.problems.iter().cloned().chain(view.cursor.unused()) {
            self.problem(&text);
        }
        let model = view.model.as_str();
        if !self.model(model) {
            return;
        }
        self.fields_if_set(model, &[&view.title, &view.kind]);
        self.date_if_set(model, &view.date);
        if let Some((_, path)) = &view.amount {
            self.number(model, path);
        }
        for fact in &view.facts {
            self.field(model, &fact.path);
            self.form_condition(model, &fact.when);
        }
        if let Some(track) = &view.track {
            self.track(model, track);
        }
        for next in &view.next {
            self.action(model, &next.action);
            self.form_condition(model, &next.when);
        }
        for (action, when) in &view.hidden {
            self.action(model, action);
            self.condition(model, when);
        }
        for warning in &view.warnings {
            self.condition(model, &warning.when);
            if let Some(action) = &warning.action {
                self.action(model, action);
            }
        }
        self.form_condition(model, &view.locked_when);
        self.form_condition(model, &view.edit_first_when);
        self.parts(view);
        self.flow(view);
        let ids = view.related.iter().map(|one| one.id.as_str());
        self.unique_ids("관련 문서", ids);
        for one in &view.related {
            self.related(model, one);
        }
    }

    fn related(&mut self, model: &str, one: &Related) {
        if !self.model(&one.model) {
            return;
        }
        if self.views.list_for(&one.model, &one.list).is_none() {
            self.problem(&format!("관련 문서 {}의 목록이 없습니다.", one.id));
        }
        self.condition(&one.model, &one.when);
        let Some(spot) = self.field(&one.model, &one.path) else {
            return;
        };
        if self.keep(target(spot.field)).is_some_and(|to| to != model) {
            let (id, path) = (&one.id, &one.path);
            self.problem(&format!(
                "관련 문서 {id}: {path}이(가) {model}(으)로 가지 않습니다."
            ));
        }
    }

    fn track(&mut self, model: &str, track: &Track) {
        if let Some(action) = &track.action {
            self.action(model, action);
        }
        let Some(spot) = self.field(model, &track.field) else {
            return;
        };
        if !matches!(spot.field.kind, Kind::Choice(_) | Kind::One { .. }) {
            self.problem(&format!(
                "{}은(는) choice나 many2one이 아닙니다.",
                track.field
            ));
        }
        for option in track.off.iter().chain(&track.skipped) {
            self.option(spot, option);
        }
    }

    fn parts(&mut self, view: &FormView) {
        let names = view.parts.iter().map(|part| match part {
            Part::Section(section) => section.id.as_str(),
            Part::Lines(lines) => lines.field.as_str(),
            Part::Totals(totals) => totals.id.as_str(),
        });
        self.unique_ids("부분", names);
        let sections = view.parts.iter().filter_map(|part| match part {
            Part::Section(section) => Some(&section.items),
            _ => None,
        });
        let paths = sections.flat_map(|items| items.iter().map(|item| item.path.as_str()));
        self.once("항목", paths);
        for part in &view.parts {
            match part {
                Part::Section(section) => self.section(&view.model, section),
                Part::Lines(lines) => self.lines(&view.model, lines),
                Part::Totals(totals) => {
                    self.form_condition(&view.model, &totals.when);
                    for row in &totals.rows {
                        self.form_condition(&view.model, &row.when);
                        self.number(&view.model, &row.path);
                    }
                }
            }
        }
    }

    fn section(&mut self, model: &str, section: &Section) {
        for text in section
            .problems
            .iter()
            .cloned()
            .chain(section.cursor.unused())
        {
            self.problem(&format!("{} 구역: {text}", section.id));
        }
        self.groups(&section.groups);
        self.form_condition(model, &section.when);
        for condition in &section.internal_when {
            self.condition(model, condition);
        }
        for item in &section.items {
            if let Some(spot) = self.field(model, &item.path)
                && matches!(spot.field.kind, Kind::Many { .. })
            {
                self.problem(&format!(
                    "{}은(는) one2many이므로 lines로 보입니다.",
                    item.path
                ));
            }
            self.groups(&item.groups);
            for condition in [&item.readonly_when, &item.required_when, &item.when] {
                self.form_condition(model, condition);
            }
        }
    }

    fn lines(&mut self, model: &str, lines: &Lines) {
        for text in lines.problems.iter().cloned().chain(lines.cursor.unused()) {
            self.problem(&format!("{} 표: {text}", lines.field));
        }
        self.groups(&lines.groups);
        self.form_condition(model, &lines.when);
        for condition in &lines.internal_when {
            self.condition(model, condition);
        }
        let Some(spot) = self.field(model, &lines.field) else {
            return;
        };
        if !spot.field.kind.is_x2many() {
            self.problem(&format!("{}은(는) 여러 건이 아닙니다.", lines.field));
            return;
        }
        if lines.field.contains('.') {
            self.problem(&format!(
                "{}은(는) 다른 기록의 줄이므로 표로 보일 수 없습니다.",
                lines.field
            ));
        }
        let Some(line) = self.keep(target(spot.field)) else {
            return;
        };
        if lines.columns.is_empty() {
            self.problem(&format!("{} 표에 열이 없습니다.", lines.field));
        }
        self.once("열", lines.columns.iter().map(|it| it.path.as_str()));
        for column in &lines.columns {
            self.field(line, &column.path);
            self.groups(&column.groups);
            self.form_condition(line, &column.readonly_when);
            self.form_condition(model, &column.when);
            self.form_condition(model, &column.when_read);
            for condition in &column.internal_when {
                self.condition(model, condition);
            }
        }
        self.form_condition(line, &lines.fixed_when);
        self.order(line, &lines.sort);
        if !lines.sequence.is_empty() {
            self.number(line, &lines.sequence);
        }
        if let Some(sections) = &lines.sections {
            self.field(line, &sections.text);
            if let Some(kind) = self.field(line, &sections.kind) {
                self.section_kind(kind);
            }
        }
    }

    fn section_kind(&mut self, kind: Spot<'_>) {
        let has = |wanted: &str| options(kind.field).iter().any(|(key, _)| key == wanted);
        if !has("section") || !has("note") {
            self.problem(&format!(
                "{}에는 section과 note 선택지가 있어야 합니다.",
                kind.field.name
            ));
        }
    }

    fn flow(&mut self, view: &FormView) {
        let ids = view.steps.iter().map(|step| step.id.as_str());
        self.unique_ids("흐름", ids);
        for step in &view.steps {
            self.step(view, step);
        }
        for path in &view.flow_of {
            let Some(spot) = self.field(&view.model, path) else {
                continue;
            };
            let Some(other) = self.keep(target(spot.field)) else {
                continue;
            };
            let has_steps = |form: &FormView| !form.steps.is_empty();
            if !self.views.forms.get(other).is_some_and(has_steps) {
                self.problem(&format!("{other} 폼에는 흐름이 없습니다."));
            }
        }
    }

    fn step(&mut self, view: &FormView, step: &Step) {
        let model = if step.path.is_empty() {
            view.model.as_str()
        } else {
            let Some(spot) = self.field(&view.model, &step.path) else {
                return;
            };
            match self.keep(target(spot.field)) {
                Some(model) => model,
                None => return,
            }
        };
        if !self.views.forms.contains_key(model) {
            self.problem(&format!("흐름에 있는 {model}의 폼이 없습니다."));
        }
        if let Some(condition) = &step.done_when {
            self.condition(model, condition);
        }
    }

    fn only_for(&mut self, view: &DialogView, param: &Param) {
        let Some((choice, answer)) = &param.only_for else {
            return;
        };
        let has_answer = |other: &Param| match &other.kind {
            ParamKind::Choice(options) => options.iter().any(|(key, _)| key == answer),
            _ => false,
        };
        let mut others = view.params.iter().filter(|other| other.name == *choice);
        if !others.any(has_answer) {
            self.problem(&format!(
                "입력 {}: {choice}에는 {answer} 답이 없습니다.",
                param.name
            ));
        }
    }

    pub(super) fn dialog(&mut self, view: &DialogView) {
        self.at(format!("대화상자 {}", view.name));
        for text in view.problems.iter().cloned().chain(view.cursor.unused()) {
            self.problem(&text);
        }
        self.unique_ids("대화상자", [view.name.as_str()].into_iter());
        self.params(&view.params);
        if view.buttons.is_empty() {
            self.problem("run으로 실행할 행동을 정해야 합니다.");
        }
        if self.model(&view.model) {
            for button in &view.buttons {
                self.action(&view.model, &button.action);
            }
            for condition in view.titles.iter().map(|(when, _)| when) {
                self.condition(&view.model, condition);
            }
            for param in &view.params {
                self.condition(&view.model, &param.when);
                self.only_for(view, param);
                if let ParamKind::Table(columns) = &param.kind {
                    for column in columns {
                        self.condition(&view.model, &column.when);
                    }
                }
            }
        }
    }
}

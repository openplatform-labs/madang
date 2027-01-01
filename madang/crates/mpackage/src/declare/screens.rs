//! Menus, lists, forms and the dialogs of reviews.

mod rules;
mod ways;

use super::parts::{confirmed, names};
use crate::check::{Checker, Mode, Sort};
use crate::fault::{Faults, Got, fault};
use crate::read::{
    ButtonDecl, FormDecl, FormPart, InForm, InList, KindDecl, ListDecl, ListPart, Package, RuleKind,
};
use mkernel::Registry;
use mui::{
    DialogSize, DialogView, Facet, FormView, Lines, ListView, Param, Related, Screens, Section,
    Step, Tone,
};

const STAGES: [&str; 6] = ["crm", "sale", "purchase", "stock", "account", "base"];

pub fn declare(package: &Package, reg: &Registry, s: &mut Screens, faults: &mut Faults) {
    let menus = package.menus.iter().filter(|_| !package.is_off);
    for menu in menus {
        faults.rule = format!("menu {}", menu.name);
        if !STAGES.contains(&menu.stage.as_str()) {
            faults.add(menu.line, &format!("{}: 없는 단계입니다.", menu.stage));
        }
        s.stage_group(&menu.stage, &key(package, &menu.name), &menu.label);
    }
    let maker = Maker { package, reg };
    for list in &package.lists {
        faults.rule = format!("list {}", list.model);
        maker.list(list, s, faults);
    }
    for form in &package.forms {
        faults.rule = format!("form {}", form.model);
        maker.form(form, s, faults);
    }
    for decl in &package.automations {
        faults.rule = format!("automates {}", decl.model);
        if package.forms.iter().any(|form| form.model == decl.rules) {
            let text = format!("{}: form은 마당이 만듭니다. 지우십시오.", decl.rules);
            faults.add(decl.line, &text);
            continue;
        }
        rules::form(package, decl, s);
    }
    for rule in &package.rules {
        if let RuleKind::Button(button) = &rule.what
            && !package.is_off
        {
            faults.rule = rule.title.clone();
            maker.dialog(&rule.model, button, s);
        }
    }
}

/// Two modules may call their menus the same.
fn key(package: &Package, menu: &str) -> String {
    format!("{}.{menu}", package.head.name)
}

struct Maker<'p> {
    package: &'p Package,
    reg: &'p Registry,
}

impl Maker<'_> {
    /// What the user can't see is left out of a screen, but a condition may hold for anybody.
    fn checker(&self, mode: Mode) -> Checker<'_> {
        Checker::new(self.reg, self.package, mode)
    }

    /// Whether the module may put something there.
    fn place(&self, line: usize, model: &str, is_new: bool) -> Got<()> {
        if !self.reg.has_model(model) {
            return Err(fault(line, &format!("{model}: 없는 모델입니다.")));
        }
        if self.checker(Mode::User).has_made(model) != is_new {
            return Err(fault(
                line,
                "자기 모델의 화면은 새로 만들고, 마당의 화면에는 extend로 더하십시오.",
            ));
        }
        if !is_new && !self.package.head.extends.iter().any(|it| it == model) {
            return Err(fault(line, "더한다고 머리의 extends에 적지 않았습니다."));
        }
        Ok(())
    }

    fn paths(&self, line: usize, model: &str, paths: &[String]) -> Got<()> {
        for path in paths {
            self.checker(Mode::User).walk(line, model, path, false)?;
        }
        Ok(())
    }

    fn list(&self, decl: &ListDecl, s: &mut Screens, faults: &mut Faults) {
        if faults
            .keep(self.place(decl.line, &decl.model, decl.is_new))
            .is_none()
        {
            return;
        }
        let filters: Vec<&String> = decl
            .parts
            .iter()
            .filter_map(|part| match &part.what {
                InList::Filter(name, ..) => Some(name),
                _ => None,
            })
            .collect();
        if decl.is_new {
            if !self.package.menus.iter().any(|menu| menu.name == decl.menu) {
                faults.add(decl.line, &format!("{}: 없는 메뉴입니다.", decl.menu));
            }
            let mut view = ListView::new(&decl.model, &decl.title).no_new_button();
            // Without a stage it isn't on the rail, but the way back from a document still leads to it.
            if !self.package.is_off {
                view = view.stage(&key(self.package, &decl.menu));
            }
            for part in &decl.parts {
                view = self.in_list(view, decl, part, &filters, faults);
            }
            self.once(decl, faults);
            s.list(view);
        } else if !self.package.is_off {
            s.change_list(&decl.model, |view: ListView| {
                let mut view = view;
                for part in &decl.parts {
                    view = self.in_list(view, decl, part, &filters, faults);
                }
                view
            });
        }
    }

    fn in_list(
        &self,
        view: ListView,
        decl: &ListDecl,
        part: &ListPart,
        filters: &[&String],
        faults: &mut Faults,
    ) -> ListView {
        let (line, model) = (part.line, decl.model.as_str());
        let view = if part.after.is_empty() {
            view
        } else {
            view.after(&part.after)
        };
        let known = |name: &String| {
            if filters.contains(&name) {
                return Ok(());
            }
            Err(fault(line, &format!("{name}: 없는 filter입니다.")))
        };
        match &part.what {
            InList::Columns(paths) => {
                faults.keep(self.paths(line, model, paths));
                view.columns(&names(paths))
            }
            InList::Filter(name, title, test) => {
                match faults.keep(self.checker(Mode::User).domain(Some(test), model)) {
                    Some(domain) => view.facet(Facet::new(name, title, domain)),
                    None => view,
                }
            }
            InList::Selected(chosen) => {
                for name in chosen {
                    faults.keep(known(name));
                }
                view.selected(&names(chosen))
            }
            InList::Sort(order) => {
                faults.keep(self.checker(Mode::User).order(line, model, order));
                view.sort(order)
            }
            InList::Only(test) => {
                match faults.keep(self.checker(Mode::Full).domain(Some(test), model)) {
                    Some(domain) => view.only(domain),
                    None => view,
                }
            }
            InList::Todo(_) | InList::New(_) if self.package.is_off => view,
            InList::Todo(name) => {
                faults.keep(known(name));
                view.todo(name)
            }
            InList::New(label) => view.new_button(label),
            InList::Group(paths) => {
                for path in paths {
                    faults.keep(self.group(line, model, path));
                }
                view.group_by(&names(paths))
            }
            InList::Card(paths) => {
                faults.keep(self.paths(line, model, paths));
                view
            }
            InList::Board(..) | InList::Gantt { .. } | InList::Calendar(_) => {
                match faults.keep(self.way(view.clone(), decl, part)) {
                    Some(view) => view,
                    None => view,
                }
            }
        }
    }

    fn form(&self, decl: &FormDecl, s: &mut Screens, faults: &mut Faults) {
        if faults
            .keep(self.place(decl.line, &decl.model, decl.is_new))
            .is_none()
        {
            return;
        }
        if decl.is_new {
            let mut view = FormView::new(&decl.model);
            for part in &decl.parts {
                view = self.in_form(view, &decl.model, part, faults);
            }
            s.form(view);
        } else {
            s.change_form(&decl.model, |view: FormView| {
                let mut view = view;
                for part in &decl.parts {
                    // Switched off, only the way to its documents stays.
                    let leads = matches!(part.what, InForm::Step(..) | InForm::Related { .. });
                    if !self.package.is_off || leads {
                        view = self.in_form(view, &decl.model, part, faults);
                    }
                }
                view
            });
        }
    }

    fn in_form(
        &self,
        view: FormView,
        model: &str,
        part: &FormPart,
        faults: &mut Faults,
    ) -> FormView {
        let line = part.line;
        // What it would stand behind may be gone.
        let is_loose = self.package.is_off && !self.checker(Mode::User).has_made(model);
        let view = if part.after.is_empty() || is_loose {
            view
        } else {
            view.after(&part.after)
        };
        match &part.what {
            InForm::Track(field, off) => {
                let options = match faults.keep(self.checker(Mode::User).field(line, model, field))
                {
                    Some(Sort::Choice(options)) => options,
                    _ => Vec::new(),
                };
                for name in off {
                    if !options.iter().any(|(key, _)| key == name) {
                        faults.add(line, &format!("{name}: {field}에서 고를 수 없는 값입니다."));
                    }
                }
                view.track(field, &names(off))
            }
            InForm::Facts(paths) => {
                faults.keep(self.paths(line, model, paths));
                view.facts(&names(paths))
            }
            InForm::Next(_) if self.package.is_off => view,
            InForm::Next(buttons) => {
                let mut view = view;
                for name in buttons {
                    let known = self
                        .reg
                        .model(model)
                        .map(|model| model.action(name).is_some());
                    if !known.unwrap_or(false) {
                        faults.add(line, &format!("{name}: 없는 버튼입니다."));
                    }
                    view = view.next(name);
                }
                view
            }
            InForm::Locked(test) => {
                match faults.keep(self.checker(Mode::Full).domain(Some(test), model)) {
                    Some(domain) => view.locked_when(domain),
                    None => view,
                }
            }
            InForm::Section(name, title, paths) => {
                faults.keep(self.paths(line, model, paths));
                view.section(Section::new(name, title).fields(&names(paths)))
            }
            InForm::Table(name, title, paths) => {
                match faults.keep(self.checker(Mode::User).field(line, model, name)) {
                    Some(Sort::Links(to)) => {
                        faults.keep(self.paths(line, &to, paths));
                    }
                    Some(_) => faults.add(line, &format!("{name}: 줄이 아닙니다.")),
                    None => {}
                }
                view.lines(Lines::new(name, title).columns(&names(paths)))
            }
            InForm::Step(name, title, path) => {
                if path.is_empty() {
                    return view.step(Step::this(name, title));
                }
                let end = self.checker(Mode::User).walk(line, model, path, true);
                if let Some(end) = faults.keep(end)
                    && !matches!(end, Sort::Link(_) | Sort::Links(_))
                {
                    faults.add(line, &format!("{path}: 문서로 가지 않습니다."));
                }
                view.step(Step::new(name, title, path))
            }
            InForm::Related {
                name,
                title,
                model: other,
                path,
                when,
            } => {
                let end = self.checker(Mode::User).walk(line, other, path, true);
                if let Some(end) = faults.keep(end)
                    && !matches!(&end, Sort::Link(to) | Sort::Links(to) if to == model)
                {
                    faults.add(line, &format!("{path}: {model}(으)로 가지 않습니다."));
                }
                // Whoever may not see a field in it doesn't see the number either: `form/related.rs`.
                let test = self.checker(Mode::User).domain(when.as_ref(), other);
                match faults.keep(test) {
                    Some(when) => view.related(Related::new(name, title, other, path).when(when)),
                    None => view,
                }
            }
            InForm::Warning(text, test) => {
                match faults.keep(self.checker(Mode::Full).domain(Some(test), model)) {
                    Some(domain) => view.warning(Tone::Warn, text, domain),
                    None => view,
                }
            }
        }
    }

    fn dialog(&self, model: &str, button: &ButtonDecl, s: &mut Screens) {
        let Some(review) = &button.review else {
            return;
        };
        let last = confirmed(&button.name);
        let name = format!("{model}.{}", button.name);
        let mut view = DialogView::new(&name, &review.title, model);
        if !review.columns.is_empty() {
            let mut columns = Vec::new();
            for (place, label) in review.columns.iter().enumerate() {
                columns.push(Param::text(&crate::run::cell(place), label).readonly());
            }
            // More than three would be cut off at the side.
            if columns.len() > 3 {
                view = view.size(DialogSize::Large);
            }
            view = view.param(Param::table(crate::run::TABLE, "확인할 것", columns));
        }
        for ask in &review.asks {
            let (name, label) = (ask.name.as_str(), ask.label.as_str());
            let param = match &ask.kind {
                KindDecl::Multiline => Param::multiline(name, label),
                KindDecl::YesNo => Param::check(name, label),
                KindDecl::Integer => Param::number(name, label, 0),
                KindDecl::Number(digits) => Param::number(name, label, *digits),
                KindDecl::Date => Param::date(name, label),
                KindDecl::Link(to) => Param::record(name, label, to),
                _ => Param::text(name, label),
            };
            view = view.param(if ask.is_required {
                param.required()
            } else {
                param
            });
        }
        s.dialog(view.run(&last, &review.confirm));
        s.change_form(model, |form: FormView| form.hide(&last));
    }
}

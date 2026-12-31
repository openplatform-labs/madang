//! Names and permissions, before anything is declared.

use super::{Base, Found};
use crate::fault::{Faults, Got, fault};
use crate::read::{FieldDecl, KindDecl, ModelDecl, Package, RuleKind};
use mkernel::{Access, Kind, Registry};

/// Who may do what. Everybody may read these, but only people decide it.
const RIGHTS: [&str; 2] = ["res.users", "res.groups"];
const ADMINISTRATOR: &str = "base.system";

struct Names<'p> {
    base: &'p Base<'p>,
    /// The program without the files.
    plain: &'p Registry,
    packages: &'p [Package],
    package: &'p Package,
}

pub fn check(base: &Base<'_>, plain: &Registry, packages: &[Package]) -> Found<()> {
    let mut found = Vec::new();
    for package in packages {
        let mut faults = Faults::of(&package.head);
        let names = Names {
            base,
            plain,
            packages,
            package,
        };
        names.head(&mut faults);
        names.declarations(&mut faults);
        found.extend(faults.list);
    }
    if found.is_empty() { Ok(()) } else { Err(found) }
}

impl Names<'_> {
    fn has_model(&self, name: &str) -> bool {
        self.plain.has_model(name) || self.declared(name).is_some()
    }

    fn declared(&self, name: &str) -> Option<&ModelDecl> {
        let mut models = self.packages.iter().flat_map(|package| &package.models);
        models.find(|model| model.is_new && model.name == name)
    }

    fn head(&self, faults: &mut Faults) {
        let head = &self.package.head;
        let mut models: Vec<&String> = head.reads.keys().collect();
        models.extend(head.extends.iter().chain(&head.seeds).chain(&head.opens));
        for model in models {
            if !self.has_model(model) {
                faults.add(head.line, &format!("{model}: 없는 모델입니다."));
            }
            if self.plain.is_closed(model) {
                let text = format!("{model}: 모듈이 쓸 수 없는 모델입니다.");
                faults.add(head.line, &text);
            }
        }
        // What only the administrator or the program itself writes or sees stays so.
        for (models, access) in [(&head.seeds, Access::Create), (&head.opens, Access::Read)] {
            for model in models.iter().filter(|it| self.plain.has_model(it)) {
                let is_right = RIGHTS.contains(&model.as_str()) || model.starts_with("ir.");
                if is_right || !self.plain.is_open_to_people(model, access) {
                    let text = format!("{model}: 모듈이 심거나 보이게 할 수 없는 모델입니다.");
                    faults.add(head.line, &text);
                }
            }
        }
        for name in &head.uses {
            if self.plain.offer(name).is_none() {
                faults.add(head.line, &format!("{name}: 마당에 없는 호출입니다."));
            }
        }
        // Without this the list that the administrator reads would name modules that aren't used, or hide some.
        if !head
            .needs
            .iter()
            .any(|(name, _)| self.base.names.contains(&name.as_str()))
        {
            faults.add(head.line, "needs에 기대는 마당의 모듈을 적으십시오.");
        }
    }

    fn declarations(&self, faults: &mut Faults) {
        let package = self.package;
        let own = format!("{}.", package.head.name);
        for group in &package.groups {
            faults.rule = format!("group {}", group.code);
            if !group.code.starts_with(&own) {
                faults.add(
                    group.line,
                    &format!("그룹의 이름은 {own}으로 시작해야 합니다."),
                );
            }
            for code in &group.includes {
                if code == ADMINISTRATOR {
                    faults.add(
                        group.line,
                        "모듈의 그룹에는 관리자의 권한을 넣을 수 없습니다.",
                    );
                }
                let mut groups = self.packages.iter().flat_map(|package| &package.groups);
                if !self.plain.has_group(code) && !groups.any(|group| group.code == *code) {
                    faults.add(group.line, &format!("{code}: 없는 그룹입니다."));
                }
            }
        }
        for model in &package.models {
            faults.rule = format!("model {}", model.name);
            if model.is_new && !model.name.starts_with(&own) {
                faults.add(
                    model.line,
                    &format!("모델의 이름은 {own}으로 시작해야 합니다."),
                );
            }
            if !model.is_new && !package.head.extends.contains(&model.name) {
                let is_opened = package.head.opens.contains(&model.name);
                if !is_opened || !model.fields.is_empty() || !model.options.is_empty() {
                    faults.add(model.line, "더한다고 머리의 extends에 적지 않았습니다.");
                }
            }
            for field in &model.fields {
                faults.rule = format!("model {}.{}", model.name, field.name);
                faults.keep(self.field(model, field));
            }
            faults.rule = format!("extend {}", model.name);
            for option in &model.options {
                let known = self.plain.field(&model.name, &option.field);
                if !known.is_ok_and(|def| matches!(def.kind, Kind::Choice(_))) {
                    let text = format!("{}: 고르는 필드가 아닙니다.", option.field);
                    faults.add(option.line, &text);
                }
                if option.key != package.head.name && !option.key.starts_with(&self.prefix()) {
                    let text = format!(
                        "선택지의 이름은 {}이거나 {}로 시작해야 합니다.",
                        package.head.name,
                        self.prefix()
                    );
                    faults.add(option.line, &text);
                }
            }
        }
        self.outside(faults);
        self.counts(faults);
        for seed in &package.seeds {
            faults.rule = format!("seed {}", seed.name);
            let is_own = seed.model.starts_with(&own) && self.has_model(&seed.model);
            if !is_own && !package.head.seeds.contains(&seed.model) {
                faults.add(seed.line, "심는다고 머리의 seeds에 적지 않았습니다.");
            }
        }
    }

    fn outside(&self, faults: &mut Faults) {
        let package = self.package;
        let is_own = |name: &str| {
            let mut models = package.models.iter();
            models.any(|model| model.is_new && model.name == *name)
        };
        for rule in &package.rules {
            let RuleKind::Receive(receive) = &rule.what else {
                continue;
            };
            faults.rule = rule.title.clone();
            let start = format!("{}.", package.head.name);
            if !receive.name.starts_with(&start) {
                let text = format!("받는 일의 이름은 {start}으로 시작해야 합니다.");
                faults.add(rule.line, &text);
            }
            if !is_own(&rule.model) {
                faults.add(
                    rule.line,
                    "받은 것으로는 자기 모델의 문서만 만들 수 있습니다.",
                );
            }
        }
        for talk in &package.talks {
            faults.rule = format!("talks {}", talk.model);
            if !is_own(&talk.model) {
                faults.add(talk.line, "바깥과의 대화는 자기 모델에만 열 수 있습니다.");
            }
        }
        for send in &package.sends {
            faults.rule = format!("sends {}", send.model);
            let own = package.talks.iter().find(|talk| talk.model == send.model);
            if own.is_none() && !self.plain.talks(&send.model) {
                let text = format!(
                    "{}: 바깥과의 대화가 없는 문서입니다. 자기 모델이면 talks를 적으십시오.",
                    send.model
                );
                faults.add(send.line, &text);
            }
            let reads = |group: &&String| own.is_none_or(|own| own.groups.contains(*group));
            if !send.groups.iter().all(|group| reads(&group)) {
                faults.add(
                    send.line,
                    "보내는 그룹은 대화를 읽을 수 있어야 하므로 talks의 for에도 적으십시오.",
                );
            }
        }
    }

    /// Only where the program does something with the number.
    fn counts(&self, faults: &mut Faults) {
        for count in &self.package.counts {
            faults.rule = format!("counts {}", count.lines);
            if !self.plain.takes_tallies(&count.model) {
                let text = format!("{}: 모듈이 셀 자리가 없는 문서입니다.", count.model);
                faults.add(count.line, &text);
            }
        }
    }

    fn prefix(&self) -> String {
        format!("{}_", self.package.head.name)
    }

    fn field(&self, model: &ModelDecl, field: &FieldDecl) -> Got<()> {
        let bad = |text: &str| Err(fault(field.line, text));
        let has = |mark: &str| field.marks.contains(mark);
        if !model.is_new {
            if !field.name.starts_with(&self.prefix()) {
                return bad(&format!(
                    "더하는 필드의 이름은 {}로 시작해야 합니다.",
                    self.prefix()
                ));
            }
            if has("required") || !(has("readonly") || field.formula.is_some()) {
                return bad(
                    "마당의 모델에 더하는 필드는 readonly여야 하고 required가 아니어야 합니다.",
                );
            }
        }
        let is_written = field.default.is_some() || !field.number.is_empty() || has("required");
        if field.formula.is_some() && is_written {
            return bad("따라 나오는 값에는 default, number, required를 붙이지 못합니다.");
        }
        if !field.number.is_empty() && field.kind != KindDecl::Text {
            return bad("번호는 text에만 붙입니다.");
        }
        let is_link = matches!(field.kind, KindDecl::Link(_));
        if !is_link && (field.limit.is_some() || !field.on_delete.is_empty()) {
            return bad("limit과 on_delete는 link에만 붙입니다.");
        }
        if field.on_delete == "clear" && has("required") {
            return bad("반드시 있어야 하는 연결은 비울 수 없습니다.");
        }
        match &field.kind {
            KindDecl::Link(to) if !self.has_model(to) => bad(&format!("{to}: 없는 모델입니다.")),
            KindDecl::Lines(to, inverse) => {
                let mut models = self.package.models.iter().filter(|own| own.name == *to);
                let back = models.find_map(|own| own.fields.iter().find(|it| it.name == *inverse));
                if back.is_some_and(|back| back.kind == KindDecl::Link(model.name.clone())) {
                    return Ok(());
                }
                bad("lines는 이 모듈이 선언한, 이 문서를 가리키는 link의 이름이어야 합니다.")
            }
            KindDecl::Money(currency) if currency.contains('.') => {
                bad("통화는 같은 모델의 필드여야 합니다.")
            }
            _ => Ok(()),
        }
    }
}

//! The form of the rules that people write for documents of a module. It is the same for every module: what a rule can't
//! use isn't asked for.

use crate::read::{AutomationDecl, KindDecl, Package};
use mkernel::{Automation, Domain, field};
use mui::{FormView, Item, Screens, Section, Step, Tone};

const TODO: &str = "todo";

pub(super) fn form(package: &Package, decl: &AutomationDecl, s: &mut Screens) {
    let of = |name: &str| package.models.iter().find(move |it| it.name == name);
    let (Some(rules), Some(model)) = (of(&decl.rules), of(&decl.model)) else {
        return;
    };
    let mut when = Section::new("cause", "언제").fields(&["cause"]);
    for name in &decl.watches {
        let watched = model.fields.iter().find(|it| it.name == *name);
        if watched.is_some_and(|it| matches!(it.kind, KindDecl::Choice(_))) {
            let is_meant = field("cause").eq(name.as_str());
            when = when.item(
                Item::new(&Automation::value_field(name))
                    .when(is_meant.clone())
                    .required_when(is_meant),
            );
        }
    }
    let gives = || -> Domain { field("does").eq(TODO) };
    let acts = Section::new("act", "무엇을")
        .fields(&["does"])
        .item(Item::new("what").when(gives()).required_when(gives()))
        .item(Item::new("days").when(gives()));
    let mut whom = Section::new("people", "누구에게").note(
        "그때 그 문서를 볼 수 있는 사람에게만 갑니다. 스스로 바꾼 사람에게는 알리지 않습니다.",
    );
    for path in &decl.people {
        whom = whom.item(Item::new(&Automation::person_field(path)));
    }
    let whom = whom
        .item(Item::new("to_followers").when(gives().negate()))
        .fields(&["person_id"]);
    let has_failed = || field("problem").is_set();
    s.form(
        FormView::new(&decl.rules)
            .warning(
                Tone::Warn,
                "이 자동화가 하지 못한 일이 있습니다. 아래의 '마지막 문제'를 보십시오. 사람이 한 일은 그대로 남아 있습니다.",
                has_failed(),
            )
            .section(Section::new("main", &rules.label).fields(&[
                "name",
                Automation::SCOPE,
                "is_on",
                "author_id",
            ]))
            .section(when)
            .section(acts)
            .section(whom)
            .section(
                Section::new("trouble", "마지막 문제")
                    .fields(&["problem", "problem_on", "failed_id"])
                    .when(has_failed()),
            )
            .step(Step::this("this", &rules.label)),
    );
}

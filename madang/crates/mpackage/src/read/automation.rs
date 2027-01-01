//! Which documents of a module people may write rules for, and what such a rule can say. See `mkernel::Automation`.

use super::{AutomationDecl, FieldDecl, KindDecl, ModelDecl, Names, Package, alone, unknown};
use crate::fault::{Faults, Got, fault};
use crate::parse::{self, Ast, Cursor, Form};
use crate::text::Line;
use mkernel::{Automation, Value};
use std::collections::BTreeSet;

const USERS: &str = "res.users";

/// `automates project.task by project.automation in project_id`, with `watch …` and `people …` below it.
pub fn automates(at: &mut Cursor<'_>, line: &Line, names: &mut Names) -> Got<AutomationDecl> {
    let model = at.name()?;
    at.must_word("by")?;
    let rules = at.name()?;
    at.must_word("in")?;
    let scope = at.short_name()?;
    at.end()?;
    names.take(line.no, "automates", &model)?;
    names.take(line.no, "automation by", &rules)?;
    let mut decl = AutomationDecl {
        line: line.no,
        model,
        rules,
        scope,
        watches: Vec::new(),
        people: Vec::new(),
    };
    for below in &line.below {
        let mut at = Cursor::new(below);
        let word = at.name()?;
        let place = match word.as_str() {
            "watch" => &mut decl.watches,
            "people" => &mut decl.people,
            _ => return unknown(below, &word),
        };
        if !place.is_empty() {
            return Err(fault(below.no, &format!("{word}: 두 번 적었습니다.")));
        }
        *place = at.names()?;
        at.end()?;
        alone(below)?;
        let once: BTreeSet<&String> = place.iter().collect();
        if once.len() != place.len() {
            return Err(fault(
                below.no,
                &format!("{word}: 같은 이름이 두 번 있습니다."),
            ));
        }
    }
    if decl.watches.is_empty() || decl.people.is_empty() {
        return Err(fault(
            line.no,
            "무엇이 바뀌면(watch)과 누구에게(people)를 적으십시오.",
        ));
    }
    Ok(decl)
}

/// Once everything is read: the model of the rules gets its fields, as if the module had written them out.
pub fn fields(package: &mut Package, faults: &mut Faults) {
    for decl in package.automations.clone() {
        faults.rule = format!("automates {}", decl.model);
        let made = make(package, &decl);
        let Some(fields) = faults.keep(made) else {
            continue;
        };
        let mut models = package.models.iter_mut();
        let Some(rules) = models.find(|it| it.is_new && it.name == decl.rules) else {
            continue;
        };
        for field in fields {
            if rules.fields.iter().any(|own| own.name == field.name) {
                let text = format!("{}: 자동화가 만드는 필드의 이름입니다.", field.name);
                faults.add(decl.line, &text);
            }
            rules.fields.push(field);
        }
        if rules.title.is_empty() {
            rules.title = "name".to_string();
        }
    }
    faults.rule = String::new();
}

fn make(package: &Package, decl: &AutomationDecl) -> Got<Vec<FieldDecl>> {
    let bad = |text: String| fault(decl.line, &text);
    let model = own(package, &decl.model)
        .ok_or_else(|| bad(format!("{}: 이 모듈의 모델이 아닙니다.", decl.model)))?;
    if own(package, &decl.rules).is_none() || decl.rules == decl.model {
        return Err(bad(format!(
            "{}: 규칙을 담을 이 모듈의 모델을 따로 선언하십시오.",
            decl.rules
        )));
    }
    let scope = field_of(model, &decl.scope);
    let scope = scope.filter(|it| matches!(it.kind, KindDecl::Link(_)));
    let scope = scope.ok_or_else(|| bad(format!("{}: link가 아닙니다.", decl.scope)))?;
    let maker = Maker { line: decl.line };
    let yes = || Some(maker.is(Value::Bool(true)));
    let no = || Some(maker.is(Value::Bool(false)));
    let word = |text: &str| Some(maker.is(Value::from(text)));
    let mut causes = Vec::new();
    let mut values = Vec::new();
    for name in &decl.watches {
        let watched = field_of(model, name)
            .filter(|it| it.marks.contains("tracked"))
            .ok_or_else(|| bad(format!("{name}: tracked인 필드만 살필 수 있습니다.")))?;
        if !watched.only_for.is_empty() {
            return Err(bad(for_some(name)));
        }
        match &watched.kind {
            KindDecl::Choice(options) => {
                causes.push((
                    name.clone(),
                    format!("'{}' 값이 정한 값이 됨", watched.label),
                ));
                let value = KindDecl::Choice(options.clone());
                let label = format!("'{}' 값", watched.label);
                values.push(maker.field(&Automation::value_field(name), &label, value));
            }
            KindDecl::Link(_) => {
                causes.push((name.clone(), format!("'{}' 값이 바뀜", watched.label)));
            }
            _ => return Err(bad(format!("{name}: choice나 link만 살필 수 있습니다."))),
        }
    }
    let first = causes.first().map_or("", |(key, _)| key.as_str());
    let first = word(first);
    let acts = vec![
        ("tell".to_string(), "알리기".to_string()),
        ("todo".to_string(), "할 일 맡기기".to_string()),
    ];
    let user = || KindDecl::Link(USERS.to_string());
    let mut made = vec![
        maker
            .field("name", "이름", KindDecl::Text)
            .marked("required"),
        maker
            .field(Automation::SCOPE, &scope.label, scope.kind.clone())
            .marked("required")
            .gone("with"),
        maker.field("is_on", "켬", KindDecl::YesNo).starting(yes()),
        maker
            .field("cause", "무엇이 바뀌면", KindDecl::Choice(causes))
            .marked("required")
            .starting(first),
    ];
    made.extend(values);
    made.push(
        maker
            .field("does", "하는 일", KindDecl::Choice(acts))
            .marked("required")
            .starting(word("tell")),
    );
    for path in &decl.people {
        if let Some(name) = hidden_step(package, model, path) {
            return Err(bad(for_some(&name)));
        }
        let label = person(package, model, path)
            .ok_or_else(|| bad(format!("{path}: 사용자로 가는 link가 아닙니다.")))?;
        let name = Automation::person_field(path);
        made.push(maker.field(&name, &label, KindDecl::YesNo).starting(no()));
    }
    made.extend([
        maker
            .field("to_followers", "따르는 사람", KindDecl::YesNo)
            .starting(no()),
        maker.field("person_id", "정한 사람", user()).gone("clear"),
        maker.field("what", "할 일", KindDecl::Text),
        maker
            .field("days", "기한(며칠 뒤)", KindDecl::Integer)
            .starting(Some(maker.is(Value::Int(3)))),
        maker
            .field("author_id", "규칙을 정한 사람", user())
            .marked("readonly")
            .marked("no_copy")
            .gone("clear")
            .starting(Some(parse::at(
                decl.line,
                Form::Path(vec!["me".to_string()]),
            ))),
        maker
            .field("problem", "문제", KindDecl::Text)
            .marked("readonly")
            .marked("no_copy"),
        maker
            .field("problem_on", "문제가 난 날", KindDecl::Date)
            .marked("readonly")
            .marked("no_copy"),
        maker
            .field(
                "failed_id",
                &format!("문제가 난 {}", model.label),
                KindDecl::Link(model.name.clone()),
            )
            .marked("readonly")
            .marked("no_copy")
            .gone("clear"),
    ]);
    Ok(made)
}

fn own<'p>(package: &'p Package, name: &str) -> Option<&'p ModelDecl> {
    let mut models = package.models.iter();
    models.find(|it| it.is_new && it.name == name)
}

fn field_of<'m>(model: &'m ModelDecl, name: &str) -> Option<&'m FieldDecl> {
    model.fields.iter().find(|it| it.name == name)
}

/// What these people are called, if the way leads to one of them through documents of the module.
fn person(package: &Package, model: &ModelDecl, path: &str) -> Option<String> {
    let mut here = Some(model);
    let mut last = None;
    for name in path.split('.') {
        let field = field_of(here?, name)?;
        let KindDecl::Link(to) = &field.kind else {
            return None;
        };
        here = own(package, to);
        last = Some((to, &field.label));
    }
    last.and_then(|(to, label)| (to == USERS).then(|| label.clone()))
}

/// What a rule does is told to everybody who reads the document, and would tell what is in a field for some.
fn for_some(name: &str) -> String {
    format!("{name}: only_for를 적은 필드는 자동화에 쓸 수 없습니다.")
}

/// The first field on the way that only some may see.
fn hidden_step(package: &Package, model: &ModelDecl, path: &str) -> Option<String> {
    let mut here = Some(model);
    for name in path.split('.') {
        let field = field_of(here?, name)?;
        if !field.only_for.is_empty() {
            return Some(name.to_string());
        }
        let KindDecl::Link(to) = &field.kind else {
            return None;
        };
        here = own(package, to);
    }
    None
}

struct Maker {
    line: usize,
}

impl Maker {
    fn is(&self, value: Value) -> Ast {
        parse::at(self.line, Form::Is(value))
    }

    fn field(&self, name: &str, label: &str, kind: KindDecl) -> FieldDecl {
        FieldDecl {
            line: self.line,
            name: name.to_string(),
            label: label.to_string(),
            kind,
            help: String::new(),
            default: None,
            formula: None,
            number: String::new(),
            limit: None,
            only_for: Vec::new(),
            on_delete: String::new(),
            marks: BTreeSet::new(),
            counted: None,
        }
    }
}

impl FieldDecl {
    fn marked(mut self, mark: &str) -> FieldDecl {
        self.marks.insert(mark.to_string());
        self
    }

    fn gone(mut self, on_delete: &str) -> FieldDecl {
        self.on_delete = on_delete.to_string();
        self
    }

    fn starting(mut self, default: Option<Ast>) -> FieldDecl {
        self.default = default;
        self
    }
}

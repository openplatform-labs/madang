//! Groups, models, first records and rules.

use crate::check::rule::Body;
use crate::check::{Checker, Mode, fits};
use crate::fault::{Faults, Got, fault};
use crate::read::{
    AllowDecl, Counted, FieldDecl, KindDecl, ModelDecl, Package, RuleDecl, RuleKind, SeedDecl,
    SendDecl,
};
use crate::read::{all, done};
use crate::run::run;
use mbase::Res;
use mkernel::script::{Duty, Expr, Script, Source};
use mkernel::*;

/// The name of a record that is called like another one.
const LINKED_TITLE: &str = "linked_title";

/// The action behind the dialog of a button with a review.
pub fn confirmed(button: &str) -> String {
    format!("{button}_confirm")
}

/// Only what rules can name.
pub fn sketch(package: &Package, b: &mut Builder) -> Res<()> {
    groups(package, b);
    for model in &package.models {
        let mut fields = Vec::new();
        for field in &model.fields {
            fields.push((
                field.name.clone(),
                plain(field, is_out_of_reach(package, model)),
            ));
        }
        add(model, fields, b).done()?;
    }
    Ok(())
}

fn groups(package: &Package, b: &mut Builder) {
    for group in &package.groups {
        b.group(&group.code, &group.label, &names(&group.includes));
    }
}

pub fn names(owned: &[String]) -> Vec<&str> {
    owned.iter().map(|name| name.as_str()).collect()
}

fn pairs(owned: &[(String, String)]) -> Vec<(&str, &str)> {
    let pairs = owned.iter();
    pairs
        .map(|(key, label)| (key.as_str(), label.as_str()))
        .collect()
}

/// Whether nobody can fill the field in: the screens that a module adds to those of others go when it is switched off.
fn is_out_of_reach(package: &Package, model: &ModelDecl) -> bool {
    package.is_off && !model.is_new
}

/// The field without what an expression says.
fn plain(decl: &FieldDecl, is_out_of_reach: bool) -> Field {
    let label = decl.label.as_str();
    let mut field = match &decl.kind {
        KindDecl::Text => text(label),
        KindDecl::Multiline => multiline(label),
        KindDecl::YesNo => boolean(label),
        KindDecl::Integer => integer(label),
        KindDecl::Date => date(label),
        KindDecl::Number(digits) => decimal(label).digits(*digits),
        KindDecl::Money(currency) => money(label, currency),
        KindDecl::Choice(options) => choice(label, &pairs(options)),
        KindDecl::Link(to) => many2one(label, to),
        KindDecl::Lines(to, inverse) => one2many(label, to, inverse),
    };
    field = match decl.on_delete.as_str() {
        "refuse" => field.on_delete_restrict(),
        "with" => field.on_delete_cascade(),
        "clear" => field.on_delete_set_null(),
        _ => field,
    };
    for mark in &decl.marks {
        field = match mark.as_str() {
            "required" if is_out_of_reach => field,
            "required" => field.required(),
            "readonly" => field.readonly(),
            "no_copy" => field.no_copy(),
            "copy" => field.copy(),
            "carried" => field.carried(),
            "tracked" => field.tracked(),
            _ => field.indexed(),
        };
    }
    if !decl.only_for.is_empty() {
        field = field.groups(&names(&decl.only_for));
    }
    if !decl.help.is_empty() {
        field = field.help(&decl.help);
    }
    field
}

fn add<'b>(
    model: &ModelDecl,
    fields: Vec<(String, Field)>,
    b: &'b mut Builder,
) -> ModelBuilder<'b> {
    let mut builder = if model.is_new {
        b.model(&model.name, &model.label)
    } else {
        b.extend(&model.name)
    };
    for (name, field) in fields {
        builder = builder.field(&name, field);
    }
    for option in &model.options {
        let more = [(option.key.as_str(), option.label.as_str())];
        builder = builder.change(&option.field, |field: Field| field.add_options(&more));
    }
    if !model.order.is_empty() {
        builder = builder.order(&model.order);
    }
    let is_text = |field: &FieldDecl| field.name == model.title && field.kind == KindDecl::Text;
    if model.fields.iter().any(is_text) {
        builder = builder.title(&model.title);
    }
    if model.has_private_names {
        builder = builder.private_names();
    }
    for (fields, message) in &model.uniques {
        builder = builder.unique(&names(fields), message);
    }
    if model
        .fields
        .iter()
        .any(|field| model.is_new && field.marks.contains("tracked"))
    {
        builder = builder.logged();
    }
    builder
}

/// Everything. `reg` is that of the sketches.
pub fn declare(package: &Package, reg: &Registry, b: &mut Builder, faults: &mut Faults) -> Res<()> {
    let maker = Maker { package, reg };
    groups(package, b);
    if !package.sum.is_empty() {
        b.source(source(package));
    }
    for model in &package.models {
        let mut fields = Vec::new();
        for field in &model.fields {
            faults.rule = format!("model {}.{}", model.name, field.name);
            let made = maker.field(model, field, b);
            fields.extend(faults.keep(made).map(|made| (field.name.clone(), made)));
        }
        faults.rule = format!("model {}", model.name);
        let order = maker
            .checker(Mode::Full)
            .order(model.line, &model.name, &model.order);
        faults.keep(order);
        let linked = maker.linked_title(model);
        let mut builder = add(model, fields, b);
        if let Some(path) = faults.keep(linked).flatten() {
            builder = builder
                .field(LINKED_TITLE, related("이름", &path))
                .title(LINKED_TITLE);
        }
        for allow in &model.allows {
            for (letters, domain) in faults.keep(maker.allow(model, allow)).unwrap_or_default() {
                builder = builder.permit(&allow.group, &letters, domain);
            }
        }
        // The rights stay as they are declared: one that an administrator has switched off must be the same afterwards.
        if package.is_off && model.is_new {
            builder = builder.restrict("cud", Domain::Nothing);
        }
        for (letters, test) in &model.only {
            let domain = maker.checker(Mode::Full).domain(Some(test), &model.name);
            if let Some(domain) = faults.keep(domain) {
                builder = builder.restrict(letters, domain);
            }
        }
        if let Some(talk) = package.talks.iter().find(|it| it.model == model.name) {
            faults.rule = format!("talks {}", talk.model);
            for group in &talk.groups {
                faults.keep(maker.checker(Mode::Full).group(talk.line, group));
            }
            // What was said can still be read while the module is switched off.
            let sends = package.sends.iter();
            let sends = sends.filter(|it| it.model == model.name && !package.is_off);
            let senders: Vec<&str> = sends.flat_map(|it| names(&it.groups)).collect();
            builder = builder.talks_for(&names(&talk.groups), &senders);
        }
        builder.done()?;
    }
    for count in &package.counts {
        faults.rule = format!("counts {}", count.lines);
        let model = package.models.iter().find(|it| it.name == count.model);
        let lines = model.and_then(|it| it.fields.iter().find(|it| it.name == count.lines));
        let Some(KindDecl::Lines(from, link)) = lines.map(|it| &it.kind) else {
            faults.add(count.line, "세는 lines가 없습니다.");
            continue;
        };
        let tally = Tally {
            model: from.clone(),
            link: link.clone(),
            done: done(&count.lines),
            all: all(&count.lines),
        };
        b.tally(&count.model, tally)?;
    }
    for decl in &package.automations {
        b.automate(Automation {
            model: decl.model.clone(),
            rules: decl.rules.clone(),
            scope: decl.scope.clone(),
            watches: decl.watches.clone(),
            people: decl.people.clone(),
            is_on: !package.is_off,
        })?;
    }
    for decl in &package.extras {
        b.take_extras(&decl.model, &decl.company)?;
    }
    for send in &package.sends {
        faults.rule = format!("sends {}", send.model);
        faults.keep(maker.receiver_of(send));
    }
    for seed in &package.seeds {
        faults.rule = format!("seed {}", seed.name);
        maker.seed(seed, b, faults);
    }
    for rule in &package.rules {
        faults.rule = rule.title.clone();
        let is_asked = matches!(rule.what, RuleKind::Button(_) | RuleKind::Receive(_));
        if !(package.is_off && is_asked) {
            maker.rule(rule, b, faults)?;
        }
    }
    Ok(())
}

fn source(package: &Package) -> Source {
    let mut source = Source {
        name: package.head.name.clone(),
        sum: package.sum.clone(),
        ..Source::default()
    };
    for model in &package.models {
        if model.is_new {
            source.models.push(model.name.clone());
            continue;
        }
        for field in &model.fields {
            source.fields.push((model.name.clone(), field.name.clone()));
        }
    }
    source
}

/// Whether the lines lead to what is counted.
fn is_way_of(field: &FieldDecl, counted: &Counted) -> bool {
    matches!(&field.kind, KindDecl::Lines(model, link) if *model == counted.model && *link == counted.link)
}

/// Gathers the fields of a condition. No if it looks at anything whose changes nobody would see, such as the day.
fn own_fields(test: &Domain, found: &mut Vec<String>) -> bool {
    match test {
        Domain::All | Domain::Nothing => true,
        Domain::Not(inner) => own_fields(inner, found),
        Domain::And(parts) | Domain::Or(parts) => {
            parts.iter().all(|part: &Domain| own_fields(part, found))
        }
        Domain::Test {
            path,
            value: Operand::Value(_) | Operand::OneOf(_),
            ..
        } if !path.contains('.') => {
            if !found.contains(path) {
                found.push(path.clone());
            }
            true
        }
        _ => false,
    }
}

struct Maker<'p> {
    package: &'p Package,
    reg: &'p Registry,
}

impl<'p> Maker<'p> {
    fn checker(&self, mode: Mode) -> Checker<'p> {
        Checker::new(self.reg, self.package, mode)
    }

    fn script(&self, model: &str, duty: Duty, b: &mut Builder) -> usize {
        b.script(Script {
            run,
            module: self.package.head.name.clone(),
            model: model.to_string(),
            duty,
        })
    }

    fn field(&self, model: &ModelDecl, decl: &FieldDecl, b: &mut Builder) -> Got<Field> {
        let mut field = plain(decl, is_out_of_reach(self.package, model));
        let sort = self
            .checker(Mode::Full)
            .sort(decl.line, &model.name, &decl.name)?;
        for group in &decl.only_for {
            self.checker(Mode::Full).group(decl.line, group)?;
        }
        if let KindDecl::Money(currency) = &decl.kind {
            let currency = self
                .checker(Mode::Full)
                .sort(decl.line, &model.name, currency)?;
            if currency != crate::check::Sort::Link("res.currency".to_string()) {
                return Err(fault(
                    decl.line,
                    "money에는 통화로 가는 link의 이름을 적으십시오.",
                ));
            }
        }
        if !decl.number.is_empty() {
            let code = format!("{}.{}", model.name, decl.name);
            let mut sequence = Sequence::new(&code, &decl.label, &decl.number);
            if decl.number.contains("{yy}") || decl.number.contains("{year}") {
                sequence = sequence.yearly();
            }
            b.sequence(sequence);
            field = field.numbered(&code);
        }
        if let Some(ast) = &decl.default {
            let mut value = self.checker(Mode::User).default(ast, &sort)?;
            if !fits(&sort, &value) {
                return Err(fault(decl.line, "default가 필드의 종류에 맞지 않습니다."));
            }
            field = match std::mem::replace(&mut value.expr, Expr::Is(Value::Null)) {
                Expr::Is(value) => field.default(Operand::Value(value)),
                expr => field.default_scripted(self.script(&model.name, Duty::Default(expr), b)),
            };
        }
        if let Some(counted) = &decl.counted {
            let mut checker = self.checker(Mode::Full);
            let test = checker.domain(counted.test.as_ref(), &counted.model)?;
            let mut reads = Vec::new();
            if !own_fields(&test, &mut reads) {
                return Err(fault(
                    decl.line,
                    "세는 조건에는 세는 문서 자신의 필드와 적어 둔 값만 쓸 수 있습니다.",
                ));
            }
            let mut back = model.fields.iter().filter(|it| is_way_of(it, counted));
            let back = back.next().map_or("", |it| it.name.as_str());
            let mut deps = vec![back.to_string()];
            deps.extend(reads.iter().map(|name| format!("{back}.{name}")));
            let duty = Duty::Count {
                field: decl.name.clone(),
                model: counted.model.clone(),
                link: counted.link.clone(),
                test,
            };
            let script = self.script(&model.name, duty, b);
            field = field.compute_scripted(script, &names(&deps)).stored();
        }
        if let Some(ast) = &decl.formula {
            let mut checker = self.checker(Mode::Formula).bare(&model.name);
            let value = checker.expr(ast)?;
            if !fits(&sort, &value) {
                return Err(fault(decl.line, "식이 필드의 종류에 맞지 않습니다."));
            }
            if checker.reads.is_empty() {
                return Err(fault(decl.line, "식에 문서의 값이 하나도 없습니다."));
            }
            let duty = Duty::Compute(decl.name.clone(), value.expr);
            let script = self.script(&model.name, duty, b);
            let reads: Vec<String> = checker.reads.into_iter().collect();
            field = field.compute_scripted(script, &names(&reads)).stored();
        }
        if let (Some(limit), KindDecl::Link(to)) = (&decl.limit, &decl.kind) {
            let mut checker = self.checker(Mode::Full).on(&model.name);
            field = field.limit_to(checker.domain(Some(limit), to)?);
        }
        Ok(field)
    }

    /// Where the name is that a record takes from another one.
    fn linked_title(&self, model: &ModelDecl) -> Got<Option<String>> {
        let mut fields = model.fields.iter();
        let bad = || {
            fault(
                model.line,
                "title은 이 모델의 text나, 이름이 있는 문서로 가는 link여야 합니다.",
            )
        };
        let link = match fields
            .find(|field| field.name == model.title)
            .map(|it| &it.kind)
        {
            None if model.title.is_empty() => return Ok(None),
            Some(KindDecl::Text) => return Ok(None),
            Some(KindDecl::Link(to)) => to,
            _ => return Err(bad()),
        };
        let title = self
            .reg
            .title_of(link)
            .map_err(|_| bad())?
            .ok_or_else(bad)?;
        // Whoever reads the new record reads the name, so it has to be one that everybody may know.
        if self.reg.has_private_names(link) || self.reg.is_secret(link, title) {
            let text =
                format!("{link}: 이름을 아무에게나 보이지 않는 문서라 title로 쓸 수 없습니다.");
            return Err(fault(model.line, &text));
        }
        Ok(Some(format!("{}.{title}", model.title)))
    }

    /// With `with`, whoever may change the document may do anything with its lines.
    fn allow(&self, model: &ModelDecl, allow: &AllowDecl) -> Got<Vec<(String, Domain)>> {
        let line = allow.line;
        let checker = &mut self.checker(Mode::Full);
        checker.group(line, &allow.group)?;
        if !model.is_new {
            if allow.letters != "r" || !self.package.head.opens.contains(&model.name) {
                return Err(fault(
                    line,
                    "마당의 모델은 머리의 opens에 적고 read만 허락할 수 있습니다.",
                ));
            }
            if !allow
                .group
                .starts_with(&format!("{}.", self.package.head.name))
            {
                return Err(fault(
                    line,
                    "마당의 문서는 이 모듈의 그룹에게만 보일 수 있습니다.",
                ));
            }
        }
        let domain = checker.domain(allow.test.as_ref(), &model.name)?;
        if allow.with.is_empty() {
            return Ok(vec![(allow.letters.clone(), domain)]);
        }
        let sort = checker.field(line, &model.name, &allow.with)?;
        if !matches!(sort, crate::check::Sort::Link(_)) {
            return Err(fault(
                line,
                "with 뒤에는 문서로 가는 link의 이름을 적으십시오.",
            ));
        }
        let mut found = Vec::new();
        for letter in allow.letters.chars() {
            let access = if letter == 'r' {
                Access::Read
            } else {
                Access::Update
            };
            let follows = field(&allow.with).allows(access);
            found.push((letter.to_string(), follows.and(domain.clone())));
        }
        Ok(found)
    }

    fn seed(&self, seed: &SeedDecl, b: &mut Builder, faults: &mut Faults) {
        let mut values = Vec::new();
        for (name, ast) in &seed.values {
            let mut checker = self.checker(Mode::Full);
            let value = checker.sort(ast.line, &seed.model, name).and_then(|sort| {
                let value = checker.default(ast, &sort)?;
                if fits(&sort, &value) {
                    return Ok(value.expr);
                }
                Err(fault(ast.line, &format!("{name}에 맞지 않는 값입니다.")))
            });
            values.extend(faults.keep(value).map(|value| (name.clone(), value)));
        }
        for field in self.reg.fields(&seed.model).unwrap_or_default() {
            if field.has_to_be_given() && !seed.values.iter().any(|(name, _)| *name == field.name) {
                faults.add(seed.line, &format!("{}을(를) 적어야 합니다.", field.name));
            }
        }
        let duty = Duty::Seed {
            key: format!("{}.{}", self.package.head.name, seed.name),
            values,
        };
        let script = self.script(&seed.model, duty, b);
        b.seed_scripted(script);
    }

    /// Whoever gets a letter is a partner that the document names.
    fn receiver_of(&self, send: &SendDecl) -> Got<()> {
        let sort = self
            .checker(Mode::User)
            .field(send.line, &send.model, &send.to)?;
        if sort != crate::check::Sort::Link("res.partner".to_string()) {
            return Err(fault(
                send.line,
                "to 뒤에는 이 문서에 적힌 거래처(res.partner)로 가는 link의 이름을 적으십시오.",
            ));
        }
        Ok(())
    }

    fn rule(&self, rule: &RuleDecl, b: &mut Builder, faults: &mut Faults) -> Res<()> {
        let model = rule.model.as_str();
        let is_own = self.checker(Mode::Full).has_made(model);
        if !self.reg.has_model(model) {
            faults.add(rule.line, &format!("{model}: 없는 모델입니다."));
            return Ok(());
        }
        if !is_own && !self.package.head.extends.iter().any(|it| it == model) {
            faults.add(
                rule.line,
                &format!("{model}에 더한다고 머리의 extends에 적지 않았습니다."),
            );
        }
        match &rule.what {
            RuleKind::Guard(when, body) => {
                let mut checker = self.checker(Mode::Full).on(model);
                for path in when {
                    faults.keep(checker.walk(rule.line, model, path, true));
                }
                let body = checker.body(body, Body::Guard, faults);
                let script = self.script(model, Duty::Guard(body), b);
                b.extend(model)
                    .constraint_scripted(&names(when), script)
                    .done()
            }
            RuleKind::React(when, body) => {
                let mut checker = self.checker(Mode::Full).on(model);
                for name in when {
                    faults.keep(checker.field(rule.line, model, name));
                }
                let body = checker.body(body, Body::React, faults);
                let script = self.script(model, Duty::React(body), b);
                b.extend(model)
                    .on_change_scripted(&names(when), script)
                    .done()
            }
            RuleKind::Receive(receive) => {
                let mut checker = self.checker(Mode::User);
                let made = checker.receive(rule.line, model, receive, faults);
                let script = self.script(model, Duty::Receive(made), b);
                let mut receiver = Receiver::scripted(&receive.name, &receive.label, script);
                for part in &receive.parts {
                    let kind = match part.kind {
                        KindDecl::Multiline => PartKind::Text,
                        KindDecl::YesNo => PartKind::YesNo,
                        KindDecl::Integer => PartKind::Whole,
                        KindDecl::Number(_) => PartKind::Number,
                        KindDecl::Date => PartKind::Day,
                        _ => PartKind::Line,
                    };
                    receiver = if part.is_required {
                        receiver.required(&part.name, kind)
                    } else {
                        receiver.part(&part.name, kind)
                    };
                }
                b.receive(receiver);
                Ok(())
            }
            RuleKind::Button(button) => {
                for group in &button.groups {
                    faults.keep(self.checker(Mode::Full).group(rule.line, group));
                }
                let known = self.reg.model(model)?;
                for name in [button.name.clone(), confirmed(&button.name)] {
                    if known.action(&name).is_some() {
                        faults.add(rule.line, &format!("{name}: 이미 있는 버튼입니다."));
                    }
                }
                let test = button.test.as_ref();
                let when = self.checker(Mode::Full).domain(test, model);
                let when = faults.keep(when).unwrap_or(Domain::Nothing);
                let mut made = self.checker(Mode::Button).on(model).button(button, faults);
                if let Some(review) = &mut made.review {
                    review.name = format!("{model}.{}", button.name);
                }
                let groups = names(&button.groups);
                // `for` and `where` say all about who may press it. The rules of `only` are for what users write.
                let dress = |action: Action| {
                    let action = action.read_only().groups(&groups);
                    action.visible_when(when.clone())
                };
                let mut last = button.name.clone();
                let mut label = button.label.as_str();
                if let (Some(review), Some(decl)) = (&made.review, &button.review) {
                    let first = self.script(model, Duty::Review(review.clone()), b);
                    b.extend(model)
                        .action(dress(Action::scripted(&button.name, label, first)))
                        .done()?;
                    last = confirmed(&button.name);
                    label = decl.confirm.as_str();
                }
                let script = self.script(model, Duty::Button(made), b);
                b.extend(model)
                    .action(dress(Action::scripted(&last, label, script)))
                    .done()
            }
        }
    }
}

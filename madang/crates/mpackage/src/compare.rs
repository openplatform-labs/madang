//! What a new version of a module may do that the old one may not, and which of its rules are others, for the administrator
//! to see before he allows it. The words are those of the files. Whether a condition lets more through than before is not
//! judged here: a mistake in that would call a wider right a smaller one.

use crate::read::{FieldDecl, KindDecl, ModelDecl, Package, RuleKind, lines_of};
use crate::store::counted;
use crate::text::{Line, Token, Word};
use std::collections::{BTreeMap, BTreeSet};

/// A bracket after one of these isn't that of a call.
const JOINING: [&str; 7] = ["and", "or", "not", "in", "where", "one", "limit"];
const NO_TERMS: &str = "조건 없음";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gain {
    pub text: String,
    /// The group whose members get it. Empty if it isn't for one.
    pub group: String,
}

#[derive(Debug, Clone, Default)]
pub struct Differences {
    pub gains: Vec<Gain>,
    /// Conditions that are others now, with what they were.
    pub terms: Vec<String>,
    pub losses: Vec<String>,
    /// Guards, buttons and reactions that are gone, others, or new, and whatever else is other about a field or a model.
    pub rules: Vec<String>,
    /// What people read differently on old documents.
    pub labels: Vec<String>,
    pub by_hand: Vec<String>,
    /// New fields that have a value from the start. The old version couldn't take the records any more.
    pub filled: Vec<String>,
}

/// What is allowed, or what limits it, by the words for it.
#[derive(Default)]
struct Rights(BTreeMap<String, Right>);

#[derive(Default)]
struct Right {
    group: String,
    /// Several lines may say something of the same.
    terms: BTreeSet<String>,
}

impl Rights {
    fn put(&mut self, text: String, group: &str, terms: &str) {
        let right = self.0.entry(text).or_default();
        right.group = group.to_string();
        right.terms.insert(terms.to_string());
    }
}

impl Right {
    fn terms(&self) -> String {
        let terms: Vec<&str> = self.terms.iter().map(|text| text.as_str()).collect();
        terms.join(" / ")
    }
}

/// One version of the module.
struct Side<'p> {
    package: &'p Package,
    lines: Vec<Line>,
}

/// Each version with the text of its file, which has been read without a fault.
pub fn compare(old: (&Package, &str), new: (&Package, &str)) -> Differences {
    let old = Side {
        package: old.0,
        lines: lines_of(old.1),
    };
    let new = Side {
        package: new.0,
        lines: lines_of(new.1),
    };
    let mut found = Differences::default();
    for (text, right, was) in both(&old.rights(&new), &new.rights(&old)) {
        match (was, right) {
            (None, Some(right)) => found.gains.push(Gain {
                text: with_terms(&text, &right.terms()),
                group: right.group.clone(),
            }),
            (Some(_), None) => found.losses.push(text),
            (Some(was), Some(right)) => found.other_terms(&text, was, right),
            (None, None) => {}
        }
    }
    // The other way round: whoever takes a limit away gives something.
    for (text, limit, was) in both(&old.limits(&new), &new.limits(&old)) {
        match (was, limit) {
            (None, Some(limit)) => found
                .losses
                .push(with_terms(&format!("새 제한: {text}"), &limit.terms())),
            (Some(was), None) => found.gains.push(Gain {
                text: with_terms(&format!("없어진 제한: {text}"), &was.terms()),
                group: String::new(),
            }),
            (Some(was), Some(limit)) => found.other_terms(&text, was, limit),
            (None, None) => {}
        }
    }
    found.rules = rules(&old, &new);
    found.words(old.package, new.package);
    found.seeds(&old, &new);
    found
}

type Pair<'r> = (String, Option<&'r Right>, Option<&'r Right>);

/// Each with what it is now and what it was.
fn both<'r>(old: &'r Rights, new: &'r Rights) -> Vec<Pair<'r>> {
    let names: BTreeSet<&String> = old.0.keys().chain(new.0.keys()).collect();
    names
        .into_iter()
        .map(|name| (name.clone(), new.0.get(name), old.0.get(name)))
        .collect()
}

fn with_terms(text: &str, terms: &str) -> String {
    if terms.is_empty() {
        return text.to_string();
    }
    format!("{text} ({terms})")
}

fn terms_of(right: &Right) -> String {
    let terms = right.terms();
    if terms.is_empty() {
        return NO_TERMS.to_string();
    }
    terms
}

impl Differences {
    fn other_terms(&mut self, text: &str, was: &Right, now: &Right) {
        if was.terms.iter().eq(now.terms.iter()) {
            return;
        }
        self.terms.push(format!(
            "{text}\n  전: {}\n  후: {}",
            terms_of(was),
            terms_of(now)
        ));
    }

    fn words(&mut self, old: &Package, new: &Package) {
        for model in &new.models {
            let was = old.models.iter().find(|it| it.name == model.name);
            for field in &model.fields {
                let known = was.and_then(|it| field_of(it, &field.name));
                let Some(known) = known else {
                    let is_filled = field.default.is_some()
                        || field.formula.is_some()
                        || field.counted.is_some();
                    if is_filled && (was.is_some() || !model.is_new) {
                        self.filled
                            .push(format!("{} '{}'", model.name, field.label));
                    }
                    continue;
                };
                self.renamed(&model.name, &known.label, &field.label);
                if let (KindDecl::Choice(before), KindDecl::Choice(now)) =
                    (&known.kind, &field.kind)
                {
                    for (key, label) in now {
                        if let Some((_, before)) = before.iter().find(|(it, _)| it == key) {
                            self.renamed(&model.name, before, label);
                        }
                    }
                }
            }
            for option in &model.options {
                let options = was.map_or(&[][..], |it| it.options.as_slice());
                let same = options
                    .iter()
                    .find(|it| it.field == option.field && it.key == option.key);
                if let Some(before) = same {
                    self.renamed(&model.name, &before.label, &option.label);
                }
            }
        }
    }

    fn renamed(&mut self, model: &str, old: &str, new: &str) {
        if old != new {
            self.labels
                .push(format!("{model}: '{old}'의 이름이 '{new}'이(가) 됩니다."));
        }
    }

    fn seeds(&mut self, old: &Side<'_>, new: &Side<'_>) {
        let name = &new.package.head.name;
        for seed in &new.package.seeds {
            let mut known = old.package.seeds.iter();
            if let Some(was) = known.find(|it| it.name == seed.name)
                && old.block(was.line) != new.block(seed.line)
            {
                self.by_hand.push(format!(
                    "직접 고칠 것: 처음 자료 {name}.{}은(는) 새 버전에서 달라졌지만 있던 그대로 둡니다.",
                    seed.name
                ));
            }
        }
    }
}

fn field_of<'m>(model: &'m ModelDecl, name: &str) -> Option<&'m FieldDecl> {
    model.fields.iter().find(|field| field.name == name)
}

impl Side<'_> {
    fn line(&self, no: usize) -> Option<&Line> {
        fn find(lines: &[Line], no: usize) -> Option<&Line> {
            for line in lines {
                if line.no == no {
                    return Some(line);
                }
                if let Some(found) = find(&line.below, no) {
                    return Some(found);
                }
            }
            None
        }
        find(&self.lines, no)
    }

    /// The words of a line from this one on, also of a line right below it.
    fn from(&self, no: usize, words: &[&str]) -> String {
        let Some(line) = self.line(no) else {
            return String::new();
        };
        let lines = std::iter::once(line).chain(line.below.iter());
        for line in lines {
            let is_first = |token: &Token| matches!(&token.word, Word::Name(name) if words.contains(&name.as_str()));
            if let Some(place) = line.tokens.iter().position(is_first) {
                return said(line.tokens.get(place..).unwrap_or_default());
            }
        }
        String::new()
    }

    /// A declaration with all that belongs to it, one text for each line. Remarks and where it stands don't count.
    fn block(&self, no: usize) -> Vec<String> {
        fn put(line: &Line, depth: usize, found: &mut Vec<String>) {
            found.push(format!("{}{}", "  ".repeat(depth), said(&line.tokens)));
            for below in &line.below {
                put(below, depth.saturating_add(1), found);
            }
        }
        let mut found = Vec::new();
        if let Some(line) = self.line(no) {
            put(line, 0, &mut found);
        }
        found
    }

    fn rights(&self, other: &Side<'_>) -> Rights {
        let mut found = Rights::default();
        let head = &self.package.head;
        for (what, names) in [
            ("마당의 업무를 부름", &head.uses),
            ("필드, 규칙, 화면을 더함", &head.extends),
            ("처음 자료를 넣음", &head.seeds),
            ("이 모듈의 그룹에게 보임", &head.opens),
        ] {
            for name in names {
                found.put(format!("{what}: {name}"), "", "");
            }
        }
        for talk in &self.package.talks {
            for group in &talk.groups {
                let text = format!("{group}: {}의 바깥 대화 읽기", talk.model);
                found.put(text, group, "");
            }
        }
        for send in &self.package.sends {
            for group in &send.groups {
                let text = format!("{group}: {}에서 바깥으로 보내기", send.model);
                found.put(text, group, &format!("받는 사람 {}", send.to));
            }
        }
        for (model, counted) in counted(self.package) {
            found.put(format!("진척에 넣을 것을 셈: {model} ← {counted}"), "", "");
        }
        for decl in &self.package.automations {
            let text = format!(
                "바뀌면 사람이 정한 대로 알리거나 할 일을 맡김: {}",
                decl.model
            );
            found.put(text, "", &format!("정하는 곳 {}", decl.rules));
        }
        for decl in &self.package.extras {
            let text = format!("회사마다 항목을 더할 수 있음: {}", decl.model);
            found.put(text, "", "");
        }
        for (model, fields) in &head.reads {
            for field in fields {
                found.put(format!("{model}을(를) 읽음: {field}"), "", "");
            }
        }
        for group in &self.package.groups {
            for include in &group.includes {
                let text = format!("{} 그룹이 이 권한을 가짐: {include}", group.code);
                found.put(text, &group.code, "");
            }
        }
        for model in &self.package.models {
            for allow in &model.allows {
                let terms = self.from(allow.line, &["with", "where"]);
                for letter in allow.letters.chars() {
                    let text = format!("{}: {} {}", allow.group, model.name, word_for(letter));
                    found.put(text, &allow.group, &terms);
                }
            }
            for field in &model.fields {
                self.seen_by(model, field, other, &mut found);
            }
        }
        for rule in &self.package.rules {
            if let RuleKind::Receive(receive) = &rule.what {
                let parts: Vec<&str> = receive.parts.iter().map(|it| it.name.as_str()).collect();
                let text = format!("바깥에서 받음: {} → {}", receive.name, rule.model);
                found.put(text, "", &parts.join(", "));
            }
            if let RuleKind::Button(button) = &rule.what {
                let terms = self.from(rule.line, &["where"]);
                for group in &button.groups {
                    let text = format!("{group}: {} '{}' 버튼", rule.model, button.label);
                    found.put(text, group, &terms);
                }
            }
        }
        found
    }

    /// Only of a field that both versions have, and that not everybody sees in one of them.
    fn seen_by(&self, model: &ModelDecl, field: &FieldDecl, other: &Side<'_>, found: &mut Rights) {
        let mut models = other.package.models.iter();
        let known = models.find(|it| it.name == model.name);
        let Some(known) = known.and_then(|it| field_of(it, &field.name)) else {
            return;
        };
        for group in &field.only_for {
            // Who may see what everybody could see has gained nothing.
            if !known.only_for.is_empty() {
                let text = format!("{group}: {}의 '{}' 보기", model.name, field.name);
                found.put(text, group, "");
            }
        }
    }

    fn limits(&self, other: &Side<'_>) -> Rights {
        let mut found = Rights::default();
        for model in &self.package.models {
            if model.has_private_names {
                let text = format!("{}의 이름은 볼 수 있는 사람에게만 보임", model.name);
                found.put(text, "", "");
            }
            for (letters, test) in &model.only {
                let terms = self.from(test.line, &["where"]);
                for letter in letters.chars() {
                    let text = format!("{} {}", model.name, word_for(letter));
                    found.put(text, "", &terms);
                }
            }
            for field in &model.fields {
                if field.limit.is_some() {
                    let text = format!("{}의 '{}'에서 고를 수 있는 것", model.name, field.name);
                    found.put(text, "", &self.from(field.line, &["limit"]));
                }
                if !field.only_for.is_empty() {
                    let text = format!("{}의 '{}'은(는) 정한 그룹만 봄", model.name, field.name);
                    found.put(text, "", "");
                }
                // A field that only one version has is no limit less.
                if other.has(model, field) {
                    held(model, field, &mut found);
                }
            }
        }
        found
    }

    fn has(&self, model: &ModelDecl, field: &FieldDecl) -> bool {
        let known = self.package.models.iter().find(|it| it.name == model.name);
        known.is_some_and(|it| field_of(it, &field.name).is_some())
    }

    /// Guards, buttons, reactions and what may not be there twice, by their first line without its conditions.
    /// Of what both versions have, fields and models too, so that nothing that is other goes unsaid.
    fn rules(&self, other: &Side<'_>) -> BTreeMap<String, Vec<String>> {
        let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for rule in &self.package.rules {
            let name = match &rule.what {
                RuleKind::Button(button) => format!("버튼 {} '{}'", rule.model, button.name),
                RuleKind::Receive(receive) => format!("받기 '{}'", receive.name),
                RuleKind::Guard(when, _) => format!("지키기 {} ({})", rule.model, when.join(", ")),
                RuleKind::React(when, _) => format!("반응 {} ({})", rule.model, when.join(", ")),
            };
            // Two guards may look at the same fields.
            found.entry(name).or_default().extend(self.block(rule.line));
        }
        for count in &self.package.counts {
            let name = format!("셈 {} '{}'", count.model, count.lines);
            found.insert(name, self.block(count.line));
        }
        for decl in &self.package.automations {
            let name = format!("자동화 {}", decl.model);
            found.insert(name, self.block(decl.line));
        }
        for decl in &self.package.extras {
            let name = format!("더하는 항목 {}", decl.model);
            found.insert(name, self.block(decl.line));
        }
        for model in &self.package.models {
            for (fields, text) in &model.uniques {
                let name = format!("겹침 금지 {} ({})", model.name, fields.join(", "));
                found.entry(name).or_default().push(text.clone());
            }
            for field in model.fields.iter().filter(|it| other.has(model, it)) {
                let name = format!("필드 {}.{}", model.name, field.name);
                found.insert(name, self.block(field.line));
            }
            if other.package.models.iter().any(|it| it.name == model.name) {
                let shown = [("title", &model.title), ("order", &model.order)];
                let shown = shown.iter().filter(|(_, what)| !what.is_empty());
                let mut shown: Vec<String> =
                    shown.map(|(word, what)| format!("{word} {what}")).collect();
                if model.has_private_names {
                    shown.push("private_names".to_string());
                }
                found.insert(format!("모델 {}", model.name), shown);
            }
        }
        found
    }
}

fn rules(old: &Side<'_>, new: &Side<'_>) -> Vec<String> {
    let (old, new) = (old.rules(new), new.rules(old));
    let mut found = Vec::new();
    for (name, before) in &old {
        match new.get(name) {
            None => found.push(format!("없어짐: {name}\n{}", marked("  전: ", before, &[]))),
            Some(now) if now != before => {
                let is_plain = is_plain(before, now);
                let but = |other| if is_plain { other } else { &[][..] };
                let gone = marked("  전: ", before, but(now.as_slice()));
                let come = marked("  후: ", now, but(before.as_slice()));
                let mut text = format!("바뀜: {name}");
                for part in [gone, come] {
                    if !part.is_empty() {
                        text.push_str(&format!("\n{part}"));
                    }
                }
                found.push(text);
            }
            Some(_) => {}
        }
    }
    for (name, now) in new.iter().filter(|(name, _)| !old.contains_key(*name)) {
        let note = if name.starts_with("반응") {
            ". 바꾼 뒤에 일어난 일에만 돕니다. 지난 문서에는 돌리지 않습니다."
        } else {
            ""
        };
        found.push(format!(
            "새로 생김: {name}{note}\n{}",
            marked("  후: ", now, &[])
        ));
    }
    found
}

/// What keeps people from writing or deleting.
fn held(model: &ModelDecl, field: &FieldDecl, found: &mut Rights) {
    let mut put = |what: &str| {
        let text = format!("{}의 '{}': {what}", model.name, field.name);
        found.put(text, "", "");
    };
    if field.formula.is_some() || field.marks.contains("readonly") {
        put("사람이 직접 적지 못함");
    }
    if field.marks.contains("required") {
        put("비워 두지 못함");
    }
    if field.marks.contains("tracked") {
        put("고친 것이 이력에 남음");
    }
    if matches!(field.kind, KindDecl::Link(_)) {
        if field.on_delete == "refuse" {
            put("쓰는 동안 가리키는 문서를 지우지 못함");
        }
        if field.on_delete != "with" {
            put("가리키는 문서를 지워도 이 문서는 지워지지 않음");
        }
    }
}

/// Whether the lines that only one of them has say it all. They don't if the others stand in another order, or if one of
/// them has lines below it that belong to something else now.
fn is_plain(old: &[String], new: &[String]) -> bool {
    let depth = |line: &String| line.len().saturating_sub(line.trim_start().len());
    let leads = |lines: &[String], other: &[String]| {
        let below = lines.iter().skip(1);
        let mut pairs = lines.iter().zip(below);
        pairs.any(|(line, next)| {
            depth(line) > 0 && !other.contains(line) && depth(next) > depth(line)
        })
    };
    let same = |lines: &[String], other: &[String]| -> Vec<String> {
        let shared = lines.iter().filter(|line| other.contains(line));
        shared.cloned().collect()
    };
    same(old, new) == same(new, old) && !leads(old, new) && !leads(new, old)
}

/// The lines that the other one doesn't have.
fn marked(mark: &str, lines: &[String], other: &[String]) -> String {
    let own = lines.iter().filter(|line| !other.contains(line));
    let own: Vec<String> = own.map(|line| format!("{mark}{line}")).collect();
    own.join("\n")
}

fn word_for(letter: char) -> &'static str {
    match letter {
        'c' => "만들기",
        'r' => "읽기",
        'u' => "고치기",
        _ => "지우기",
    }
}

/// The words as somebody would write them.
fn said(tokens: &[Token]) -> String {
    let mut text = String::new();
    let mut is_tight = true;
    for token in tokens {
        let word = match &token.word {
            Word::Name(word) | Word::Number(word) => word.clone(),
            Word::Text(word) => {
                format!("\"{}\"", word.replace('\\', "\\\\").replace('"', "\\\""))
            }
            Word::Sign(sign) => sign.to_string(),
        };
        let is_closing = [",", ")", "]", ":"].contains(&word.as_str());
        let last = text.rsplit(' ').next().unwrap_or_default();
        let is_call = word == "("
            && last.ends_with(|it: char| it.is_ascii_alphanumeric() || it == '_')
            && !JOINING.contains(&last);
        if !is_tight && !is_closing && !is_call {
            text.push(' ');
        }
        is_tight = ["(", "["].contains(&word.as_str());
        text.push_str(&word);
    }
    text
}

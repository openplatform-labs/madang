//! From the lines of a file to its declarations. Whether the names in it exist is for `check` to say.

mod head;
mod model;
mod rule;
mod screen;

pub use head::reaches;

use crate::fault::{Faults, Got, fault};
use crate::parse::{Ast, Cursor};
use crate::text::{self, Line, Word};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_BYTES: usize = 256 * 1024;
/// They mean something in an expression, so nothing may be called so.
pub(crate) const RESERVED: [&str; 27] = [
    "this",
    "today",
    "me",
    "my_company",
    "my_companies",
    "seed",
    "ask",
    "yes",
    "no",
    "empty",
    "and",
    "or",
    "not",
    "in",
    "where",
    "order",
    "each",
    "one",
    "find",
    "sum",
    "all",
    "any",
    "count",
    "first",
    "min",
    "max",
    "round",
];

#[derive(Debug, Clone, Default)]
pub struct Package {
    pub head: Head,
    pub groups: Vec<GroupDecl>,
    /// New ones, and those of the program that get more.
    pub models: Vec<ModelDecl>,
    pub seeds: Vec<SeedDecl>,
    pub menus: Vec<MenuDecl>,
    pub lists: Vec<ListDecl>,
    pub forms: Vec<FormDecl>,
    pub rules: Vec<RuleDecl>,
    /// A2UI, as it stands in the file.
    pub about: String,
    /// The administrator has switched the module off. Its documents can be read, and what guards them goes on.
    pub is_off: bool,
}

impl Package {
    /// Whether it writes when others change something. Switched off, it would leave its documents behind.
    pub fn reacts(&self) -> bool {
        let mut rules = self.rules.iter();
        rules.any(|rule| matches!(rule.what, RuleKind::React(..)))
    }
}

#[derive(Debug, Clone, Default)]
pub struct Head {
    pub line: usize,
    pub name: String,
    pub label: String,
    pub maker: String,
    pub version: String,
    pub summary: String,
    /// Names, and the lowest version of a module that is a file too.
    pub needs: Vec<(String, String)>,
    /// By model.
    pub reads: BTreeMap<String, Vec<String>>,
    pub extends: Vec<String>,
    pub seeds: Vec<String>,
    pub opens: Vec<String>,
    pub uses: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct GroupDecl {
    pub line: usize,
    pub code: String,
    pub label: String,
    pub includes: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ModelDecl {
    pub line: usize,
    pub name: String,
    pub label: String,
    pub is_new: bool,
    pub fields: Vec<FieldDecl>,
    pub options: Vec<OptionDecl>,
    pub order: String,
    pub title: String,
    pub uniques: Vec<(Vec<String>, String)>,
    pub allows: Vec<AllowDecl>,
    pub only: Vec<(String, Ast)>,
}

#[derive(Debug, Clone)]
pub struct OptionDecl {
    pub line: usize,
    pub field: String,
    pub key: String,
    pub label: String,
}

/// `letters` are those of `ModelBuilder::permit`.
#[derive(Debug, Clone)]
pub struct AllowDecl {
    pub line: usize,
    pub group: String,
    pub letters: String,
    pub test: Option<Ast>,
    pub with: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum KindDecl {
    Text,
    Multiline,
    YesNo,
    Integer,
    Date,
    Number(usize),
    Money(String),
    Choice(Vec<(String, String)>),
    Link(String),
    Lines(String, String),
}

#[derive(Debug, Clone)]
pub struct FieldDecl {
    pub line: usize,
    pub name: String,
    pub label: String,
    pub kind: KindDecl,
    pub help: String,
    pub default: Option<Ast>,
    /// `= …`
    pub formula: Option<Ast>,
    pub number: String,
    pub limit: Option<Ast>,
    pub only_for: Vec<String>,
    pub on_delete: String,
    /// `required`, `readonly`, `no_copy`, `copy`, `carried`, `tracked`, `indexed`
    pub marks: BTreeSet<String>,
}

#[derive(Debug, Clone)]
pub struct SeedDecl {
    pub line: usize,
    pub name: String,
    pub model: String,
    pub values: Vec<(String, Ast)>,
}

#[derive(Debug, Clone)]
pub struct MenuDecl {
    pub line: usize,
    pub stage: String,
    pub name: String,
    pub label: String,
}

#[derive(Debug, Clone, Default)]
pub struct ListDecl {
    pub line: usize,
    pub model: String,
    pub title: String,
    pub menu: String,
    pub is_new: bool,
    pub parts: Vec<ListPart>,
}

/// `after` is the name behind which it goes, or empty.
#[derive(Debug, Clone)]
pub struct ListPart {
    pub line: usize,
    pub after: String,
    pub what: InList,
}

#[derive(Debug, Clone)]
pub enum InList {
    Columns(Vec<String>),
    Filter(String, String, Ast),
    Selected(Vec<String>),
    Sort(String),
    Only(Ast),
    Todo(String),
    New(String),
}

#[derive(Debug, Clone, Default)]
pub struct FormDecl {
    pub line: usize,
    pub model: String,
    pub is_new: bool,
    pub parts: Vec<FormPart>,
}

#[derive(Debug, Clone)]
pub struct FormPart {
    pub line: usize,
    pub after: String,
    pub what: InForm,
}

#[derive(Debug, Clone)]
pub enum InForm {
    Track(String, Vec<String>),
    Facts(Vec<String>),
    Next(Vec<String>),
    Locked(Ast),
    Section(String, String, Vec<String>),
    Table(String, String, Vec<String>),
    /// The name, the title, and the path, which is empty for `this`.
    Step(String, String, String),
    Warning(String, Ast),
}

#[derive(Debug, Clone)]
pub struct RuleDecl {
    pub line: usize,
    /// How messages call it.
    pub title: String,
    pub model: String,
    pub what: RuleKind,
}

#[derive(Debug, Clone)]
pub enum RuleKind {
    Button(Box<ButtonDecl>),
    Guard(Vec<String>, Vec<Said>),
    React(Vec<String>, Vec<Said>),
}

#[derive(Debug, Clone, Default)]
pub struct ButtonDecl {
    pub name: String,
    pub label: String,
    pub groups: Vec<String>,
    pub test: Option<Ast>,
    pub done: String,
    pub review: Option<ReviewDecl>,
    pub body: Vec<Said>,
}

#[derive(Debug, Clone, Default)]
pub struct ReviewDecl {
    pub line: usize,
    pub title: String,
    pub confirm: String,
    pub columns: Vec<String>,
    pub rows: Vec<Ast>,
    pub watch: Vec<Ast>,
    pub asks: Vec<AskDecl>,
}

#[derive(Debug, Clone)]
pub struct AskDecl {
    pub line: usize,
    pub name: String,
    pub label: String,
    pub kind: KindDecl,
    pub is_required: bool,
}

/// A statement as it is written.
#[derive(Debug, Clone)]
pub struct Said {
    pub line: usize,
    pub what: Say,
}

#[derive(Debug, Clone)]
pub enum Say {
    Let(String, Ast),
    Require(Ast, String),
    If(Ast, Vec<Said>, Vec<Said>),
    Each(String, Ast, Vec<Said>),
    /// The way to the record, then its field.
    Set(Ast, String, Ast),
    Create(String, Vec<(String, Ast)>, String),
    Call(Ast),
    Private(Vec<Said>),
}

/// Reads what it can. With faults the result is only good for finding more of them.
pub fn read(text: &str, faults: &mut Faults) -> Package {
    let mut package = Package::default();
    if text.len() > MAX_BYTES {
        faults.add(0, "파일이 너무 큽니다(최대 256 KiB).");
        return package;
    }
    let tree = text::tree(text, faults);
    let mut names = Names::default();
    for (place, line) in tree.lines.iter().enumerate() {
        faults.rule = title(line);
        let mut at = Cursor::new(line);
        if place == 0 {
            let head = head::read(line, faults);
            package.head = faults.keep(head).unwrap_or_default();
            faults.module = package.head.name.clone();
            continue;
        }
        let read = declaration(&mut at, line, &mut package, &mut names, faults);
        faults.keep(read);
    }
    // Those of single letters came before the name.
    for fault in &mut faults.list {
        if fault.module.is_empty() {
            fault.module = package.head.name.clone();
        }
    }
    faults.rule = String::new();
    if tree.lines.is_empty() {
        faults.add(0, "빈 파일입니다. module로 시작해야 합니다.");
    }
    match tree.about {
        Some((line, about)) => {
            faults.rule = "about".to_string();
            faults.keep(crate::about::check(&about, line));
            package.about = about;
            faults.rule = String::new();
        }
        None => faults.add(0, "파일의 끝에 about이 없습니다."),
    }
    package
}

fn declaration(
    at: &mut Cursor<'_>,
    line: &Line,
    package: &mut Package,
    names: &mut Names,
    faults: &mut Faults,
) -> Got<()> {
    let word = at.name()?;
    match word.as_str() {
        "group" => package.groups.push(head::group(at, line, names)?),
        "model" => package.models.push(model::model(at, line, names, faults)?),
        "extend" if at.takes_word("list") => {
            package.lists.push(screen::list(at, line, false, faults)?);
        }
        "extend" if at.takes_word("form") => {
            package.forms.push(screen::form(at, line, false, faults)?);
        }
        "extend" => package.models.push(model::extend(at, line, names, faults)?),
        "seed" => package.seeds.push(model::seed(at, line, names, faults)?),
        "menu" => package.menus.push(screen::menu(at, line, names)?),
        "list" => package.lists.push(screen::list(at, line, true, faults)?),
        "form" => package.forms.push(screen::form(at, line, true, faults)?),
        "button" => package.rules.push(rule::button(at, line, names, faults)?),
        "guard" | "react" => {
            package
                .rules
                .push(rule::guard(at, line, word == "guard", faults)?);
        }
        "module" => return at.bad("module은 파일의 첫 줄에 한 번만 적습니다."),
        _ => return Err(fault(line.no, &format!("{word}: 모르는 선언입니다."))),
    }
    Ok(())
}

/// The names that are given in one file, each with its kind: `field samples.gift.name`.
#[derive(Debug, Default)]
struct Names {
    taken: BTreeSet<String>,
}

impl Names {
    fn take(&mut self, line: usize, kind: &str, name: &str) -> Got<()> {
        if RESERVED.contains(&name) {
            return Err(fault(
                line,
                &format!("{name}: 언어가 쓰는 말이라 이름으로 쓸 수 없습니다."),
            ));
        }
        if !self.taken.insert(format!("{kind} {name}")) {
            return Err(fault(line, &format!("{name}: 두 번 적었습니다.")));
        }
        Ok(())
    }
}

/// `button send on samples.gift`, for the messages.
fn title(line: &Line) -> String {
    let mut words = Vec::new();
    for token in &line.tokens {
        match &token.word {
            Word::Name(name) if words.len() < 4 => words.push(name.as_str()),
            _ => break,
        }
    }
    words.join(" ")
}

/// Refuses lines below one that can't have any.
fn alone(line: &Line) -> Got<()> {
    match line.below.first() {
        Some(below) => Err(fault(below.no, "여기에는 들여 쓴 줄이 올 수 없습니다.")),
        None => Ok(()),
    }
}

fn unknown<T>(line: &Line, word: &str) -> Got<T> {
    Err(fault(
        line.no,
        &format!("{word}: 여기에 쓸 수 없는 말입니다."),
    ))
}

//! From the lines of a file to its declarations. Whether the names in it exist is for `check` to say.

mod automation;
mod count;
mod extras;
mod head;
mod model;
mod outside;
mod rule;
mod screen;

pub(crate) use count::{all, done};
pub(crate) use head::{LANGUAGE, PLATFORM, numbers};
pub use head::{is_newer, reaches};

use crate::bundle::{self, Piece};
use crate::fault::{Faults, Got, before, fault};
use crate::parse::{Ast, Cursor};
use crate::text::{self, Line, Word};
use std::collections::{BTreeMap, BTreeSet};

/// Of a module in a single file.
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
    pub talks: Vec<TalkDecl>,
    /// Each of them is a button among the rules too.
    pub sends: Vec<SendDecl>,
    /// Each of them has two fields among the models too.
    pub counts: Vec<CountDecl>,
    /// The rules are kept by a model of the module, which gets its fields from this.
    pub automations: Vec<AutomationDecl>,
    pub extras: Vec<ExtrasDecl>,
    /// A2UI, as it stands in the file.
    pub about: String,
    /// The administrator has switched the module off. Its documents can be read, and what guards them goes on.
    pub is_off: bool,
    /// The SHA-256 of the file. Empty where nobody keeps data by it.
    pub sum: String,
}

impl Package {
    /// Whether it writes when others change something. Switched off, it would leave its documents behind.
    pub fn reacts(&self) -> bool {
        let mut rules = self.rules.iter();
        rules.any(|rule| matches!(rule.what, RuleKind::React(..)))
    }

    /// Whether it builds on this other one.
    pub fn needs(&self, other: &Package) -> bool {
        let name = format!("{}/{}", other.head.maker, other.head.name);
        self.head.needs.iter().any(|(needed, _)| *needed == name)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Head {
    pub line: usize,
    /// Those of a bundle, in the order in which they are read. Empty for a single file.
    pub files: Vec<String>,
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
    /// See `ModelBuilder::private_names`.
    pub has_private_names: bool,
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
    /// Nobody can write it, `counts` makes it.
    pub counted: Option<Counted>,
}

/// How many records of a model lead here with this field, and meet the test.
#[derive(Debug, Clone)]
pub struct Counted {
    pub model: String,
    pub link: String,
    pub test: Option<Ast>,
}

/// `counts project_task_ids of job.element`
#[derive(Debug, Clone)]
pub struct CountDecl {
    pub line: usize,
    /// The field of the document that leads to what is counted.
    pub lines: String,
    pub model: String,
    pub done: Ast,
    pub out: Option<Ast>,
}

/// `automates project.task by project.automation in project_id`
#[derive(Debug, Clone)]
pub struct AutomationDecl {
    pub line: usize,
    /// The documents that are watched.
    pub model: String,
    pub rules: String,
    /// The link from a document to what its rules belong to.
    pub scope: String,
    pub watches: Vec<String>,
    pub people: Vec<String>,
}

/// `extras project.task in project_id.company_id`
#[derive(Debug, Clone)]
pub struct ExtrasDecl {
    pub line: usize,
    pub model: String,
    /// The way from a document to its company.
    pub company: String,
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
    /// With a period behind a date: `due_date:month`.
    Group(Vec<String>),
    /// The field of the columns, and the button that leads to each of its options. Without any, the field is written.
    Board(String, Vec<(String, String)>),
    /// What stands on a card, behind a bar and on a day.
    Card(Vec<String>),
    Gantt {
        start: String,
        end: String,
        by: String,
    },
    Calendar(String),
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
    Related {
        name: String,
        title: String,
        /// The documents that are counted, and the path in them that leads to this one.
        model: String,
        path: String,
        when: Option<Ast>,
    },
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
    Receive(Box<ReceiveDecl>),
}

/// `receives inquiry.mail "…" -> inquiry.request`
#[derive(Debug, Clone, Default)]
pub struct ReceiveDecl {
    pub name: String,
    pub label: String,
    pub parts: Vec<AskDecl>,
    pub body: Vec<Said>,
}

/// `talks inquiry.request for inquiry.user`
#[derive(Debug, Clone)]
pub struct TalkDecl {
    pub line: usize,
    pub model: String,
    pub groups: Vec<String>,
}

/// `sends inquiry.request to partner_id "…" for inquiry.user`
#[derive(Debug, Clone)]
pub struct SendDecl {
    pub line: usize,
    pub model: String,
    /// The relation to whoever gets it.
    pub to: String,
    pub groups: Vec<String>,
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
    /// The way to the address. Nobody can write it, `sends` makes it.
    Send(Ast),
}

/// Reads what it can, of a single file or of a bundle. With faults the result is only good for finding more of them.
pub fn read(text: &str, faults: &mut Faults) -> Package {
    let mut package = Package::default();
    if !bundle::is_bundle(text) {
        if text.len() > MAX_BYTES {
            faults.add(0, "파일이 너무 큽니다(최대 256 KiB).");
            return package;
        }
        let tree = text::tree(text, 0, false, faults);
        let mut lines = tree.lines.iter();
        begin(lines.next(), &mut package, faults);
        if !package.head.files.is_empty() {
            faults.add(package.head.line, head::NO_PARTS);
            package.head.files.clear();
        }
        declarations(lines, &mut package, &mut Names::default(), faults);
        count::fields(&mut package, faults);
        automation::fields(&mut package, faults);
        extras::check(&package, faults);
        introduce(
            tree.about,
            "파일의 끝에 about이 없습니다.",
            &mut package,
            faults,
        );
        return package;
    }
    match bundle::open(text) {
        Ok(pieces) => of_pieces(&pieces, &mut package, faults),
        Err(text) => faults.add(0, &text),
    }
    package
}

/// The declarations as they are written, counted like those of `read`. For a text without faults.
pub fn lines_of(text: &str) -> Vec<Line> {
    let mut nobody = Faults::default();
    if !bundle::is_bundle(text) {
        return text::tree(text, 0, false, &mut nobody).lines;
    }
    let pieces = bundle::open(text).unwrap_or_default();
    let head = pieces.iter().find(|piece| piece.path == bundle::HEAD);
    let head = head.map_or("", |piece| piece.text.as_str());
    let own = parts(head, &mut Package::default(), &mut nobody);
    let mut lines = Vec::new();
    for (place, path) in own.iter().enumerate() {
        if let Some(piece) = pieces.iter().find(|piece| piece.path == *path) {
            let first = before(place.saturating_add(1));
            lines.extend(text::tree(&piece.text, first, false, &mut nobody).lines);
        }
    }
    lines
}

fn of_pieces(pieces: &[Piece], package: &mut Package, faults: &mut Faults) {
    let text_of = |path: &str| {
        let mut pieces = pieces.iter();
        let piece = pieces.find(|piece| piece.path == path);
        piece.map(|piece| piece.text.as_str())
    };
    let own = parts(text_of(bundle::HEAD).unwrap_or_default(), package, faults);
    let mut names = Names::default();
    for (place, path) in own.iter().enumerate() {
        let Some(text) = text_of(path) else {
            let text = format!("{path}: part에 적은 파일이 없습니다.");
            faults.add(package.head.line, &text);
            continue;
        };
        let tree = text::tree(text, before(place.saturating_add(1)), false, faults);
        declarations(tree.lines.iter(), package, &mut names, faults);
        if let Some((line, _)) = tree.about {
            faults.add(line, "소개는 about.a2ui에만 적습니다.");
        }
    }
    count::fields(package, faults);
    automation::fields(package, faults);
    extras::check(package, faults);
    // What this program doesn't know may matter.
    for piece in pieces {
        if !package.head.files.contains(&piece.path) {
            let text = format!("{}: module.mod에 적지 않은 파일이 있습니다.", piece.path);
            faults.add(0, &text);
        }
    }
    let line = before(own.len().saturating_add(1)).saturating_add(1);
    let about = text_of(bundle::ABOUT).map(|text| (line, text.to_string()));
    introduce(about, "about.a2ui가 없습니다.", package, faults);
}

/// Reads the head of a bundle, and gives the paths of its parts.
pub fn parts(text: &str, package: &mut Package, faults: &mut Faults) -> Vec<String> {
    faults.files = vec![bundle::HEAD.to_string()];
    let tree = text::tree(text, 0, true, faults);
    let mut lines = tree.lines.iter();
    begin(lines.next(), package, faults);
    let more = lines.next().map(|line| line.no);
    if let Some(line) = more.or(tree.about.map(|(line, _)| line)) {
        faults.add(line, "module.mod에는 머리만 적습니다.");
    }
    let parts = package.head.files.clone();
    package.head.files.insert(0, bundle::HEAD.to_string());
    package.head.files.push(bundle::ABOUT.to_string());
    faults.files = package.head.files.clone();
    parts
}

fn begin(first: Option<&Line>, package: &mut Package, faults: &mut Faults) {
    match first {
        Some(line) => {
            faults.rule = title(line);
            let head = head::read(line, faults);
            package.head = faults.keep(head).unwrap_or_default();
            faults.module = package.head.name.clone();
        }
        None => faults.add(0, "빈 파일입니다. module로 시작해야 합니다."),
    }
    // Those of single letters came before the name.
    for fault in &mut faults.list {
        if fault.module.is_empty() {
            fault.module = package.head.name.clone();
        }
    }
    faults.rule = String::new();
}

fn declarations<'a, I: Iterator<Item = &'a Line>>(
    lines: I,
    package: &mut Package,
    names: &mut Names,
    faults: &mut Faults,
) {
    for line in lines {
        faults.rule = title(line);
        let read = declaration(&mut Cursor::new(line), line, package, names, faults);
        faults.keep(read);
    }
    faults.rule = String::new();
}

/// `about` is what the module says of itself, and the line before it.
fn introduce(
    about: Option<(usize, String)>,
    missing: &str,
    package: &mut Package,
    faults: &mut Faults,
) {
    let Some((line, about)) = about else {
        return faults.add(0, missing);
    };
    faults.rule = "about".to_string();
    faults.keep(crate::about::check(&about, line));
    package.about = about;
    faults.rule = String::new();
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
        "receives" => package
            .rules
            .push(outside::receives(at, line, names, faults)?),
        "counts" => package.counts.push(count::counts(at, line, names)?),
        "automates" => package
            .automations
            .push(automation::automates(at, line, names)?),
        "extras" => package.extras.push(extras::extras(at, line, names)?),
        "talks" => package.talks.push(outside::talks(at, line, names)?),
        "sends" => {
            let (send, button) = outside::sends(at, line, names)?;
            package.sends.push(send);
            package.rules.push(button);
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

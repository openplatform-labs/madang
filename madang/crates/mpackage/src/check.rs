//! Whether everything that a module names is there, fits, and stands in its permissions. What passes becomes the scripts
//! that `run` understands.

mod cond;
mod expr;
mod offer;
pub mod rule;

use crate::fault::{Got, fault};
use crate::parse::{Ast, Form};
use crate::read::Package;
use mkernel::script::Expr;
use mkernel::{Kind, Registry, Value};
use std::collections::BTreeSet;

/// What kind of value an expression gives.
#[derive(Debug, Clone, PartialEq)]
pub enum Sort {
    Empty,
    YesNo,
    Whole,
    Number,
    /// An amount that the user must not see, or what was made from one.
    Hidden,
    Text,
    Choice(Vec<(String, String)>),
    Date,
    Link(String),
    Links(String),
    /// Written out in the file.
    List(Vec<Typed>),
    /// Something that the language has no word for.
    Other,
}

#[derive(Debug, Clone)]
pub struct Typed {
    pub expr: Expr,
    pub sort: Sort,
    /// The path from `this`, if it is one.
    way: Option<String>,
}

impl PartialEq for Typed {
    fn eq(&self, other: &Typed) -> bool {
        self.sort == other.sort
    }
}

/// What an expression may do besides naming fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Reads with the rights of the user.
    User,
    /// Reads with the rights of the user, and calls what the program offers.
    Button,
    /// Reads everything that the head of the file names.
    Full,
    /// The same, but only what follows from the record.
    Formula,
}

#[derive(Debug, Clone)]
struct Named {
    name: String,
    sort: Sort,
    way: Option<String>,
}

/// Checks one rule or one declaration.
pub struct Checker<'p> {
    pub reg: &'p Registry,
    pub pack: &'p Package,
    mode: Mode,
    is_private: bool,
    names: Vec<Named>,
    asks: Vec<(String, Sort)>,
    /// The model whose fields need no `this`.
    bare: String,
    /// The paths from `this` that were read.
    pub reads: BTreeSet<String>,
}

impl<'p> Checker<'p> {
    pub fn new(reg: &'p Registry, pack: &'p Package, mode: Mode) -> Checker<'p> {
        Checker {
            reg,
            pack,
            mode,
            is_private: false,
            names: Vec::new(),
            asks: Vec::new(),
            bare: String::new(),
            reads: BTreeSet::new(),
        }
    }

    /// `this` is a record of this model.
    pub fn on(mut self, model: &str) -> Checker<'p> {
        self.names.push(Named {
            name: "this".to_string(),
            sort: Sort::Link(model.to_string()),
            way: Some(String::new()),
        });
        self
    }

    /// Its fields stand without `this`.
    pub fn bare(mut self, model: &str) -> Checker<'p> {
        self.bare = model.to_string();
        self.on(model)
    }

    /// Whether the module has made this model.
    pub fn has_made(&self, model: &str) -> bool {
        self.pack
            .models
            .iter()
            .any(|own| own.is_new && own.name == model)
    }

    /// Whether the module has declared this field.
    pub fn owns(&self, model: &str, field: &str) -> bool {
        let mut models = self.pack.models.iter().filter(|own| own.name == model);
        models.any(|own| own.fields.iter().any(|it| it.name == field))
    }

    /// The field of a record that the module reads.
    pub fn field(&self, line: usize, model: &str, name: &str) -> Got<Sort> {
        let sort = self.sort(line, model, name)?;
        if !self.has_made(model) && !self.owns(model, name) {
            let known = self.pack.head.reads.get(model);
            if !known.is_some_and(|fields| fields.iter().any(|field| field == name)) {
                let text =
                    format!("{model}의 {name}을(를) 읽는다고 머리의 reads에 적지 않았습니다.");
                return Err(fault(line, &text));
            }
            if matches!(self.mode, Mode::Full | Mode::Formula) && self.reg.is_secret(model, name) {
                let text = format!(
                    "{model}의 {name}은(는) 아무나 볼 수 없는 값이라 여기서 읽지 못합니다."
                );
                return Err(fault(line, &text));
            }
        }
        Ok(sort)
    }

    /// What kind of field it is, whether the module may read it or not.
    pub fn sort(&self, line: usize, model: &str, name: &str) -> Got<Sort> {
        let def = self
            .reg
            .field(model, name)
            .map_err(|_| fault(line, &format!("{model}에는 {name}이라는 필드가 없습니다.")))?;
        Ok(match &def.kind {
            Kind::Bool => Sort::YesNo,
            Kind::Int => Sort::Whole,
            Kind::Dec { .. } | Kind::Money { .. } => Sort::Number,
            Kind::Text | Kind::LongText => Sort::Text,
            Kind::Choice(options) => Sort::Choice(options.clone()),
            Kind::Date => Sort::Date,
            Kind::One { to } => Sort::Link(to.clone()),
            Kind::Many { to, .. } | Kind::Links { to } => Sort::Links(to.clone()),
            Kind::Id | Kind::DateTime | Kind::Related { .. } => Sort::Other,
        })
    }

    /// The field at the end of a path, which may go through several records if `through_lists`.
    pub fn walk(&self, line: usize, model: &str, path: &str, through_lists: bool) -> Got<Sort> {
        let mut here = Sort::Link(model.to_string());
        for name in path.split('.') {
            here = match &here {
                Sort::Link(model) => self.field(line, model, name)?,
                Sort::Links(model) if through_lists => self.field(line, model, name)?,
                _ => {
                    return Err(fault(
                        line,
                        &format!("{path}: {name} 앞은 연결이 아닙니다."),
                    ));
                }
            };
        }
        Ok(here)
    }

    /// A value for a field, where an option of a choice may stand without quotes.
    pub fn default(&mut self, ast: &Ast, field: &Sort) -> Got<Typed> {
        if let (Form::Path(parts), Sort::Choice(options)) = (&ast.form, field)
            && let [name] = parts.as_slice()
            && options.iter().any(|(key, _)| key == name)
        {
            return Ok(Typed {
                expr: Expr::Is(Value::Text(name.clone())),
                sort: Sort::Text,
                way: None,
            });
        }
        self.expr(ast)
    }

    pub fn group(&self, line: usize, code: &str) -> Got<()> {
        if self.reg.has_group(code) {
            return Ok(());
        }
        Err(fault(line, &format!("{code}: 없는 그룹입니다.")))
    }
}

/// Whether a field of this kind takes the value.
pub fn fits(field: &Sort, value: &Typed) -> bool {
    match (field, &value.sort) {
        (Sort::YesNo | Sort::Whole | Sort::Number | Sort::Other, Sort::Empty) => false,
        (_, Sort::Empty) => true,
        (Sort::Number, Sort::Whole) => true,
        (Sort::Choice(options), Sort::Text) => is_option(options, &value.expr),
        (Sort::Links(_) | Sort::Other, _) => false,
        (field, sort) => field == sort,
    }
}

/// Whether the text is written out and one of the options.
fn is_option(options: &[(String, String)], value: &Expr) -> bool {
    match value {
        Expr::Is(Value::Text(text)) => options.iter().any(|(key, _)| key == text),
        _ => false,
    }
}

/// Whether the two can be the same.
fn alike(left: &Typed, right: &Typed) -> bool {
    match (&left.sort, &right.sort) {
        (Sort::Hidden | Sort::List(_) | Sort::Other, _) | (_, Sort::Hidden | Sort::List(_)) => {
            false
        }
        (Sort::Links(_), other) | (other, Sort::Links(_)) => *other == Sort::Empty,
        (Sort::Choice(options), Sort::Text) => is_option(options, &right.expr),
        (Sort::Text, Sort::Choice(options)) => is_option(options, &left.expr),
        (Sort::Whole | Sort::Number, Sort::Whole | Sort::Number) => true,
        (Sort::YesNo | Sort::Whole | Sort::Number, Sort::Empty) => false,
        (Sort::Empty, Sort::YesNo | Sort::Whole | Sort::Number) => false,
        (Sort::Empty, _) | (_, Sort::Empty) => true,
        (left, right) => left == right,
    }
}

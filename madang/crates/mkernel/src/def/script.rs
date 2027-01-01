//! Rules that came as data, such as from the file of a module. The kernel keeps them, and calls them where it would call a
//! function of a module. What they mean is up to `Script::run`.

use super::action::Outcome;
use super::receiver::ReceiveFn;
use super::spec::{ActionFn, BatchFn, SeedFn};
use crate::domain::{Domain, Op, Operand};
use crate::tx::Tx;
use crate::vals::Vals;
use crate::value::Value;
use mbase::Res;
use std::fmt;

/// A file with a module, for the kernel to see whether it is still the one of the last start.
#[derive(Debug, Clone, Default)]
pub struct Source {
    pub name: String,
    /// Its SHA-256.
    pub sum: String,
    /// The models that it makes.
    pub models: Vec<String>,
    /// The fields that it adds to others, by model.
    pub fields: Vec<(String, String)>,
}

/// Gets the records and the arguments of an action, as far as there are some.
pub type ScriptFn = fn(&mut Tx, &Script, &[i64], &Vals) -> Res<Given>;

/// Says whether files of modules would fit together in this program, each with whether it is switched off. Only the program
/// knows, since it has the modules that they build on.
pub type Judge = Box<dyn Fn(&[(String, bool)]) -> Res<()> + Send + Sync>;

/// A place for a `Judge`. Without one no file fits.
#[derive(Default)]
pub(crate) struct Court(pub Option<Judge>);

impl fmt::Debug for Court {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Court({})", self.0.is_some())
    }
}

/// What a script gives back.
#[derive(Debug, Clone, PartialEq)]
pub enum Given {
    Nothing,
    /// Of a default.
    Value(Value),
    /// Of a button.
    Outcome(Outcome),
    /// Of what came from outside: the document that it became.
    Document(String, i64),
}

#[derive(Debug, Clone)]
pub struct Script {
    pub run: ScriptFn,
    /// The module that it belongs to.
    pub module: String,
    /// The model of `this`. Empty if there is none.
    pub model: String,
    pub duty: Duty,
}

#[derive(Debug, Clone)]
pub enum Duty {
    Guard(Vec<Statement>),
    React(Vec<Statement>),
    Default(Expr),
    /// The field and what it is.
    Compute(String, Expr),
    /// The field, and how many records of a model lead to this one and meet the test. There may be more of them than a list
    /// can have.
    Count {
        field: String,
        model: String,
        link: String,
        test: Domain,
    },
    /// Shows what a button will do.
    Review(Review),
    Button(Button),
    Receive(Receive),
    Seed {
        key: String,
        values: Vec<(String, Expr)>,
    },
}

#[derive(Debug, Clone)]
pub struct Button {
    /// What the user has to have seen before.
    pub review: Option<Review>,
    pub body: Vec<Statement>,
    /// What the user reads when it is done.
    pub done: String,
}

/// Makes a document of what a connector has brought. The parts are the answers.
#[derive(Debug, Clone)]
pub struct Receive {
    /// The body creates one record of it.
    pub model: String,
    pub body: Vec<Statement>,
    /// Whether the parts `sender`, `subject` and `body` begin its conversation.
    pub is_letter: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Review {
    /// The model and the button. It is the name of the dialog too.
    pub name: String,
    pub rows: Vec<Rows>,
    pub watch: Vec<Expr>,
    pub asks: Vec<Ask>,
}

/// Rows of the table: one, or one for each record of a list, which has a name in the cells.
#[derive(Debug, Clone)]
pub struct Rows {
    pub each: Option<(String, Expr)>,
    pub cells: Vec<Vec<Shown>>,
}

/// A part of a cell. A link shows the name of a record of `model`, and a choice its label.
#[derive(Debug, Clone)]
pub struct Shown {
    pub value: Expr,
    pub model: String,
    pub options: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
pub struct Ask {
    pub name: String,
    pub label: String,
    /// The model of a record that is asked for.
    pub model: String,
    pub is_required: bool,
}

#[derive(Debug, Clone)]
pub enum Statement {
    Let(String, Expr),
    Require(Expr, String),
    If(Expr, Vec<Statement>, Vec<Statement>),
    Each(String, Expr, Vec<Statement>),
    Set {
        record: Expr,
        model: String,
        field: String,
        value: Expr,
    },
    Create {
        model: String,
        values: Vec<(String, Expr)>,
        name: String,
    },
    Call(Call),
    /// Writes what the user has answered as `subject` and `body` to this address, about `this`. No text of a file does it,
    /// only the button that `sends` makes.
    Send {
        model: String,
        to: Expr,
    },
    /// Amounts in here are not for the user, so mistakes don't say what they were.
    Private(Vec<Statement>),
}

/// Something that a module of the program offers.
#[derive(Debug, Clone)]
pub struct Call {
    pub name: String,
    pub args: Vec<(String, Passed)>,
}

#[derive(Debug, Clone)]
pub enum Passed {
    One(Expr),
    /// Several values with names. They arrive as a list with one row.
    Set(Vec<(String, Expr)>),
    Rows(Vec<PassedRows>),
}

/// One row, or one for each record of a list.
#[derive(Debug, Clone)]
pub struct PassedRows {
    pub each: Option<(String, Expr)>,
    pub values: Vec<(String, Expr)>,
}

#[derive(Debug, Clone)]
pub enum Expr {
    Is(Value),
    Fixed(Operand),
    /// `this`, or what `let` and `each` have named.
    Name(String),
    Ask(String),
    /// The key of `Tx::seed`.
    Seed(String),
    Get(Box<Hop>),
    List(Vec<Expr>),
    Not(Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Two(Sign, Box<Expr>, Box<Expr>),
    /// An amount that the user must not see, on the left, with something else. It never fails because of that amount.
    Unseen {
        sign: Sign,
        amount: Box<Expr>,
        by: Box<Expr>,
        is_by_unseen: bool,
    },
    /// To digits, or to the unit of a currency.
    Round(Box<Expr>, Box<Expr>),
    Fold {
        fold: Fold,
        name: String,
        list: Box<Expr>,
        each: Box<Expr>,
    },
    Count(Box<Expr>),
    First(Box<Expr>),
    Find(Box<Find>),
    Call(Box<Call>),
}

/// A field of the record that `from` gives.
#[derive(Debug, Clone)]
pub struct Hop {
    pub from: Expr,
    pub model: String,
    pub field: String,
    /// The module has declared the field itself, so it reads it whoever may see it.
    pub is_own: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sign {
    Equal,
    Differs,
    Less,
    LessOrEqual,
    More,
    MoreOrEqual,
    In,
    Plus,
    Minus,
    Times,
    By,
    Min,
    Max,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fold {
    Sum,
    All,
    Any,
}

#[derive(Debug, Clone)]
pub struct Find {
    pub model: String,
    pub test: Where,
    pub order: String,
    /// Only the first one counts, so there may be more than a list can have.
    pub is_first: bool,
}

/// A condition whose right sides are found when it is used.
#[derive(Debug, Clone)]
pub enum Where {
    All,
    Not(Box<Where>),
    And(Vec<Where>),
    Or(Vec<Where>),
    Test(String, Op, Expr),
}

/// What is called for records: a function of the program, or a script by its number in the registry.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Batch {
    Function(BatchFn),
    Script(usize),
    /// Asks whether the user may have these counted, see `Builder::tally`.
    Joint(usize),
    /// Checks rules that people have written, see `Builder::automate`.
    Rules(usize),
    /// Notes who answers for such rules from now on.
    Signed(usize),
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Take {
    Function(ReceiveFn),
    Script(usize),
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Press {
    Function(ActionFn),
    Script(usize),
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Start {
    Function(SeedFn),
    Script(usize),
}

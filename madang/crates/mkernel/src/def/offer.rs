//! What modules of the program offer to rules that came as data.

use crate::tx::Tx;
use crate::vals::Vals;
use crate::value::Value;
use mbase::Res;

/// Gets the module that calls and the arguments by the names in `Arg::key`.
pub type OfferFn = fn(&mut Tx, &str, &Vals) -> Res<Value>;

/// `stock.transfer(out, warehouse: …, lines: …)`
#[derive(Debug, Clone)]
pub struct Offer {
    pub name: String,
    /// One of these stands first, and arrives as the text `way`.
    pub ways: Vec<String>,
    pub args: Vec<Arg>,
    pub gives: Gives,
    pub run: OfferFn,
}

#[derive(Debug, Clone)]
pub struct Arg {
    /// Empty for the only one of a call, which has no name in the file.
    pub name: String,
    pub key: String,
    pub kind: ArgKind,
    pub is_required: bool,
}

#[derive(Debug, Clone)]
pub enum ArgKind {
    Text,
    Number,
    /// The only place where an amount may go that the user must not see.
    Amount,
    Link(String),
    /// One record or a list of them.
    Links(String),
    /// A record of this model that the calling module has brought along.
    Seed(String),
    /// Fields that the calling module has added to one of these models. They arrive as `Vals::rows` with one row.
    Fields(Vec<String>),
    /// They arrive as `Vals::rows`.
    Rows(Vec<Arg>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gives {
    Link(String),
    /// An amount that the user must not see.
    Hidden,
}

impl Arg {
    pub fn new(name: &str, kind: ArgKind) -> Arg {
        Arg {
            name: name.to_string(),
            key: name.to_string(),
            kind,
            is_required: false,
        }
    }

    pub fn required(mut self) -> Arg {
        self.is_required = true;
        self
    }

    /// The name with which it arrives, if it is another one.
    pub fn key(mut self, key: &str) -> Arg {
        self.key = key.to_string();
        self
    }
}

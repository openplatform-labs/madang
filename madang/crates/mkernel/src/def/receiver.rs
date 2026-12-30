//! What a module does with something that a connector brings from outside.

use super::script::Take;
use crate::tx::Tx;
use crate::vals::Vals;
use mbase::Res;

/// Gets the checked parts by their names, and runs with the rights of the connection's account. Gives the document that it
/// has made or added to, as its model and id.
pub type ReceiveFn = fn(&mut Tx, &Vals) -> Res<(String, i64)>;

/// Something that may be received, such as `inquiry.mail`. An administrator allows it to each connection.
#[derive(Debug, Clone)]
pub struct Receiver {
    pub name: String,
    pub label: String,
    pub parts: Vec<Part>,
    pub(crate) run: Take,
}

#[derive(Debug, Clone)]
pub struct Part {
    pub name: String,
    pub kind: PartKind,
    pub is_required: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartKind {
    /// One line, up to 998 characters.
    Line,
    /// Up to 64 KiB.
    Text,
    Whole,
    Number,
    YesNo,
    Day,
}

impl Receiver {
    pub fn new(name: &str, label: &str, run: ReceiveFn) -> Receiver {
        Receiver::with(name, label, Take::Function(run))
    }

    /// Runs a script of `Builder::script`.
    pub fn scripted(name: &str, label: &str, script: usize) -> Receiver {
        Receiver::with(name, label, Take::Script(script))
    }

    fn with(name: &str, label: &str, run: Take) -> Receiver {
        Receiver {
            name: name.to_string(),
            label: label.to_string(),
            parts: Vec::new(),
            run,
        }
    }

    pub fn part(mut self, name: &str, kind: PartKind) -> Receiver {
        self.parts.push(Part {
            name: name.to_string(),
            kind,
            is_required: false,
        });
        self
    }

    /// The part has to be there and not be empty.
    pub fn required(mut self, name: &str, kind: PartKind) -> Receiver {
        self.parts.push(Part {
            name: name.to_string(),
            kind,
            is_required: true,
        });
        self
    }
}

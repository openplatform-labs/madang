use super::script::Press;
use super::spec::ActionFn;
use crate::domain::Domain;
use crate::vals::Vals;

/// A button on records: who may press it, and when.
#[derive(Debug, Clone)]
pub struct Action {
    pub name: String,
    pub label: String,
    pub question: String,
    pub(crate) run: Press,
    pub(crate) when: Domain,
    pub(crate) groups: Vec<String>,
    pub(crate) sudo: bool,
    pub(crate) read_only: bool,
}

/// What the screen does after an action.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// Shows the record again.
    Done,
    Open {
        model: String,
        id: i64,
    },
    OpenList {
        model: String,
        domain: Domain,
        title: String,
    },
    Dialog {
        name: String,
        args: Vals,
    },
    Notice(String),
}

impl Outcome {
    pub fn open(model: &str, id: i64) -> Outcome {
        Outcome::Open {
            model: model.to_string(),
            id,
        }
    }
}

impl Action {
    pub fn new(name: &str, label: &str, run: ActionFn) -> Action {
        Action::with(name, label, Press::Function(run))
    }

    /// Runs a script of `Builder::script`.
    pub fn scripted(name: &str, label: &str, script: usize) -> Action {
        Action::with(name, label, Press::Script(script))
    }

    fn with(name: &str, label: &str, run: Press) -> Action {
        Action {
            name: name.to_string(),
            label: label.to_string(),
            question: String::new(),
            run,
            when: Domain::All,
            groups: Vec::new(),
            sudo: false,
            read_only: false,
        }
    }

    /// The records it is for. On others it is hidden, and refused.
    pub fn visible_when(mut self, when: Domain) -> Action {
        self.when = when;
        self
    }

    /// Only for users in one of these groups.
    pub fn groups(mut self, groups: &[&str]) -> Action {
        self.groups = groups.iter().map(|group| group.to_string()).collect();
        self
    }

    /// The function runs without access checks. The user's right to the action and to update the records is checked
    /// before, but the function itself has to check any id that comes from its arguments.
    pub fn sudo(mut self) -> Action {
        self.sudo = true;
        self
    }

    /// Needs the right to read the records, not to update them.
    pub fn read_only(mut self) -> Action {
        self.read_only = true;
        self
    }

    /// The screen asks this first.
    pub fn ask(mut self, question: &str) -> Action {
        self.question = question.to_string();
        self
    }
}

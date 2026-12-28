use super::inside::HasId;
use crate::password::MIN_CHARS;
use mbase::Res;
use mkernel::{Domain, Input, Tx, Vals};

/// Something that a dialog or a report asks for. The answer has the name in the `Vals` of the action or the report.
#[derive(Debug, Clone)]
pub struct Param {
    pub name: String,
    pub label: String,
    pub kind: ParamKind,
    pub is_required: bool,
    pub placeholder: String,
    pub help: String,
    pub default: Option<Input>,
    pub computed: Option<DefaultFn>,
    /// See `when`.
    pub when: Domain,
    /// See `only_for`.
    pub only_for: Option<(String, String)>,
    /// A column that only tells something. See `readonly`.
    pub is_readonly: bool,
    /// See `splits`.
    pub can_split: bool,
}

pub type DefaultFn = fn(&mut Tx) -> Res<Input>;

#[derive(Debug, Clone)]
pub enum ParamKind {
    Text,
    Multiline,
    Number {
        digits: usize,
    },
    Date,
    /// As `(key, label)`.
    Choice(Vec<(String, String)>),
    Check,
    Record {
        model: String,
        limit: Domain,
    },
    Records {
        model: String,
        limit: Domain,
    },
    /// Rows with these params as columns. They arrive as `Vals::rows`, with `id` if the prefill gave one. Rows can't be
    /// added or removed, but see `Param::splits`.
    Table(Vec<Param>),
    /// A new password. The action gets its hash, which is made before the database is locked.
    NewPassword,
    /// A text that the browser gets from elsewhere, see `Param::download`.
    Download,
    /// The password of the user, checked before the action runs. The action doesn't get it.
    CurrentPassword,
}

impl Param {
    pub fn new(name: &str, label: &str, kind: ParamKind) -> Param {
        Param {
            name: name.to_string(),
            label: label.to_string(),
            kind,
            is_required: false,
            placeholder: String::new(),
            help: String::new(),
            default: None,
            computed: None,
            when: Domain::All,
            only_for: None,
            is_readonly: false,
            can_split: false,
        }
    }

    pub fn text(name: &str, label: &str) -> Param {
        Param::new(name, label, ParamKind::Text)
    }

    pub fn multiline(name: &str, label: &str) -> Param {
        Param::new(name, label, ParamKind::Multiline)
    }

    /// The answer is a `Value::Dec`, or without digits after the point a `Value::Int`.
    pub fn number(name: &str, label: &str, digits: usize) -> Param {
        Param::new(name, label, ParamKind::Number { digits })
    }

    pub fn date(name: &str, label: &str) -> Param {
        Param::new(name, label, ParamKind::Date)
    }

    pub fn check(name: &str, label: &str) -> Param {
        Param::new(name, label, ParamKind::Check)
    }

    pub fn choice(name: &str, label: &str, options: &[(&str, &str)]) -> Param {
        let options = options
            .iter()
            .map(|(key, label)| (key.to_string(), label.to_string()))
            .collect();
        Param::new(name, label, ParamKind::Choice(options))
    }

    /// One of the records that the user may read.
    pub fn record(name: &str, label: &str, model: &str) -> Param {
        let kind = ParamKind::Record {
            model: model.to_string(),
            limit: Domain::All,
        };
        Param::new(name, label, kind)
    }

    pub fn records(name: &str, label: &str, model: &str) -> Param {
        let kind = ParamKind::Records {
            model: model.to_string(),
            limit: Domain::All,
        };
        Param::new(name, label, kind)
    }

    pub fn table(name: &str, label: &str, columns: Vec<Param>) -> Param {
        Param::new(name, label, ParamKind::Table(columns))
    }

    /// The browser gets the text by itself and then presses the button. The address is in the arguments of the dialog under
    /// this name with `_url`, and what to say of it under that with `_note`. Only the browser knows where the text really
    /// came from, so the action has to check it.
    pub fn download(name: &str, label: &str) -> Param {
        Param::new(name, label, ParamKind::Download).required()
    }

    pub fn new_password(name: &str, label: &str) -> Param {
        Param::new(name, label, ParamKind::NewPassword)
            .required()
            .help(&format!("{MIN_CHARS}자 이상이어야 합니다."))
    }

    pub fn current_password(name: &str, label: &str) -> Param {
        Param::new(name, label, ParamKind::CurrentPassword).required()
    }

    pub fn required(mut self) -> Param {
        self.is_required = true;
        self
    }

    /// Only for the columns of a table: shown and never edited, such as what is left. The first column is readonly in any
    /// case if it is text. The answer comes from the browser, so don't count on it.
    pub fn readonly(mut self) -> Param {
        self.is_readonly = true;
        self
    }

    /// Only for a table: the user can split a row, such as goods that came in two lots. The new row stands below, has the
    /// same `id` and what can't be edited, and is otherwise empty. `AskedRow::whole` excludes a row.
    pub fn splits(mut self) -> Param {
        self.can_split = true;
        self
    }

    pub fn placeholder(mut self, text: &str) -> Param {
        self.placeholder = text.to_string();
        self
    }

    pub fn help(mut self, text: &str) -> Param {
        self.help = text.to_string();
        self
    }

    pub fn default<V: Into<Input>>(mut self, value: V) -> Param {
        self.default = Some(value.into());
        self
    }

    /// For a default such as the first day of the month. That of a record is a `Value::Ref`, not a number.
    pub fn default_with(mut self, compute: DefaultFn) -> Param {
        self.computed = Some(compute);
        self
    }

    /// The records that can be chosen. The condition may be on fields that the user can't see.
    pub fn limit_to(mut self, condition: Domain) -> Param {
        if let ParamKind::Record { limit, .. } | ParamKind::Records { limit, .. } = &mut self.kind {
            *limit = condition.trusted();
        }
        self
    }

    /// Only for dialogs: asked if this holds for all records that it is about. A column of a table may have one too.
    pub fn when(mut self, condition: Domain) -> Param {
        self.when = condition.trusted();
        self
    }

    /// Only for dialogs: shown while the choice with this name has this answer, such as the account of a difference that is
    /// written off. Otherwise its answer is empty, whatever stands in it.
    pub fn only_for(mut self, choice: &str, answer: &str) -> Param {
        self.only_for = Some((choice.to_string(), answer.to_string()));
        self
    }

    /// The values to start with: what `given` says, then the default.
    pub fn start(&self, tx: &mut Tx, given: &Vals) -> Res<Option<Input>> {
        if let Some(value) = given.get(&self.name) {
            return Ok(Some(value.clone()));
        }
        match self.computed {
            Some(compute) => compute(tx).map(Some),
            None => Ok(self.default.clone()),
        }
    }
}

impl HasId for Param {
    fn id(&self) -> &str {
        self.name.as_str()
    }
}

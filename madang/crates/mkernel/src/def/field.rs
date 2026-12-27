use super::kind::Kind;
use super::script::Batch;
use super::spec::{BatchFn, DefaultFn, InverseFn};
use crate::domain::{Domain, Operand};

/// The declaration of a field. Start from a function such as `text` or `many2one`.
#[derive(Debug, Clone)]
pub struct Field {
    pub(crate) kind: Kind,
    pub(crate) label: String,
    pub(crate) help: String,
    pub(crate) required: bool,
    pub(crate) readonly: bool,
    pub(crate) stored: bool,
    pub(crate) editable: bool,
    pub(crate) recursive: bool,
    pub(crate) copied: Option<bool>,
    pub(crate) carried: bool,
    pub(crate) default: Option<DefaultSpec>,
    pub(crate) compute: Option<FieldCompute>,
    /// Filled by a function that `ModelBuilder::compute` declares.
    pub(crate) grouped: bool,
    pub(crate) inverse: Option<InverseFn>,
    pub(crate) on_delete: Option<OnDelete>,
    pub(crate) delegate: bool,
    pub(crate) check_company: bool,
    pub(crate) limit: Option<Domain>,
    pub(crate) groups: Option<Vec<String>>,
    pub(crate) tracked: bool,
    pub(crate) indexed: bool,
    pub(crate) shown: Option<usize>,
}

#[derive(Debug, Clone)]
pub(crate) enum DefaultSpec {
    Is(Operand),
    From(DefaultFn),
    Script(usize),
    /// The next number of this sequence. A draft stays without one.
    Number(String),
}

#[derive(Debug, Clone)]
pub(crate) struct FieldCompute {
    pub run: Batch,
    pub deps: Vec<String>,
    pub reads: Vec<String>,
}

/// What happens to a many2one when the record that it points to is deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnDelete {
    Restrict,
    SetNull,
    Cascade,
}

pub fn boolean(label: &str) -> Field {
    Field::new(label, Kind::Bool)
}

pub fn integer(label: &str) -> Field {
    Field::new(label, Kind::Int)
}

/// With 6 fraction digits, unless `digits` says fewer.
pub fn decimal(label: &str) -> Field {
    Field::new(label, Kind::Dec { digits: 6 })
}

/// Rounded to the currency in the many2one `currency` of the same model.
pub fn money(label: &str, currency: &str) -> Field {
    let currency = currency.to_string();
    Field::new(label, Kind::Money { currency })
}

pub fn text(label: &str) -> Field {
    Field::new(label, Kind::Text)
}

pub fn multiline(label: &str) -> Field {
    Field::new(label, Kind::LongText)
}

pub fn date(label: &str) -> Field {
    Field::new(label, Kind::Date)
}

pub fn datetime(label: &str) -> Field {
    Field::new(label, Kind::DateTime)
}

/// One of `(key, label)`.
pub fn choice(label: &str, options: &[(&str, &str)]) -> Field {
    Field::new(label, Kind::Choice(Vec::new())).add_options(options)
}

pub fn many2one(label: &str, to: &str) -> Field {
    Field::new(label, Kind::One { to: to.to_string() })
}

/// The records of `to` whose field `inverse` points here. It stores nothing itself.
pub fn one2many(label: &str, to: &str, inverse: &str) -> Field {
    let (to, inverse) = (to.to_string(), inverse.to_string());
    Field::new(label, Kind::Many { to, inverse })
}

/// To see the same links from the other side, declare a `one2many` there with this field as its inverse.
pub fn many2many(label: &str, to: &str) -> Field {
    Field::new(label, Kind::Links { to: to.to_string() })
}

/// Shows the field at the end of a path, such as `partner_id.email`.
pub fn related(label: &str, path: &str) -> Field {
    let path = path.to_string();
    Field::new(label, Kind::Related { path })
}

impl Field {
    pub(crate) fn is_computed(&self) -> bool {
        self.compute.is_some() || self.grouped
    }

    pub(crate) fn new(label: &str, kind: Kind) -> Field {
        Field {
            kind,
            label: label.to_string(),
            help: String::new(),
            required: false,
            readonly: false,
            stored: false,
            editable: false,
            recursive: false,
            copied: None,
            carried: false,
            default: None,
            compute: None,
            grouped: false,
            inverse: None,
            on_delete: None,
            delegate: false,
            check_company: false,
            limit: None,
            groups: None,
            tracked: false,
            indexed: false,
            shown: None,
        }
    }

    pub fn label(mut self, label: &str) -> Field {
        self.label = label.to_string();
        self
    }

    pub fn help(mut self, help: &str) -> Field {
        self.help = help.to_string();
        self
    }

    /// Checked before a transaction commits. Numbers and truth values always count as filled in.
    pub fn required(mut self) -> Field {
        self.required = true;
        self
    }

    /// Users can't edit it. Code still can.
    pub fn readonly(mut self) -> Field {
        self.readonly = true;
        self
    }

    /// A fixed value, or `me()`, `my_company()`, `today()` or `now()`.
    pub fn default<V: Into<Operand>>(mut self, value: V) -> Field {
        self.default = Some(DefaultSpec::Is(value.into()));
        self
    }

    pub fn default_with(mut self, value: DefaultFn) -> Field {
        self.default = Some(DefaultSpec::From(value));
        self
    }

    /// A script of `Builder::script` gives it, with the rights of the user.
    pub fn default_scripted(mut self, script: usize) -> Field {
        self.default = Some(DefaultSpec::Script(script));
        self
    }

    /// New records get the next number of this sequence.
    pub fn numbered(mut self, sequence: &str) -> Field {
        self.default = Some(DefaultSpec::Number(sequence.to_string()));
        self
    }

    /// Computed whenever something in `deps` changes. `deps` are paths from this model such as `line_ids.qty`. The
    /// function gives the result with `Tx::assign` and leaves the value as it is where it assigns none. If one
    /// function fills several fields, declare it with `ModelBuilder::compute`.
    pub fn compute(self, run: BatchFn, deps: &[&str]) -> Field {
        self.computed(Batch::Function(run), deps)
    }

    /// The same with a script of `Builder::script`.
    pub fn compute_scripted(self, script: usize, deps: &[&str]) -> Field {
        self.computed(Batch::Script(script), deps)
    }

    fn computed(mut self, run: Batch, deps: &[&str]) -> Field {
        self.compute = Some(FieldCompute {
            run,
            deps: deps.iter().map(|dep| dep.to_string()).collect(),
            reads: Vec::new(),
        });
        self
    }

    /// What the compute function reads although a change to it shall not run it again: paths as in `compute`, or the
    /// name of a model for all of its fields. A second call adds to the first.
    pub fn reads(mut self, paths: &[&str]) -> Field {
        if let Some(compute) = &mut self.compute {
            compute
                .reads
                .extend(paths.iter().map(|path| path.to_string()));
        }
        self
    }

    /// Keeps the computed value, which makes it quick to search, sort and sum.
    pub fn stored(mut self) -> Field {
        self.stored = true;
        self
    }

    /// Users may change the computed or related value. A stored computed value stays until its dependencies change;
    /// a related value is written to the record that it comes from.
    pub fn editable(mut self) -> Field {
        self.editable = true;
        self
    }

    /// The function turns a value that was written to this computed field into writes elsewhere.
    pub fn inverse(mut self, inverse: InverseFn) -> Field {
        self.inverse = Some(inverse);
        self
    }

    /// The computed value may depend on the same field of other records, such as the parent.
    pub fn recursive(mut self) -> Field {
        self.recursive = true;
        self
    }

    pub fn copy(mut self) -> Field {
        self.copied = Some(true);
        self
    }

    pub fn no_copy(mut self) -> Field {
        self.copied = Some(false);
        self
    }

    /// For what ties the record to another one that it belongs to. `Tx::carry_on` keeps it, `Tx::copy` starts without.
    pub fn carried(mut self) -> Field {
        self.carried = true;
        self
    }

    /// The default for a required many2one.
    pub fn on_delete_restrict(mut self) -> Field {
        self.on_delete = Some(OnDelete::Restrict);
        self
    }

    /// The default for an optional many2one.
    pub fn on_delete_set_null(mut self) -> Field {
        self.on_delete = Some(OnDelete::SetNull);
        self
    }

    pub fn on_delete_cascade(mut self) -> Field {
        self.on_delete = Some(OnDelete::Cascade);
        self
    }

    /// This record is an extension of the one that it points to: that one is created along with it, and its fields
    /// appear here.
    pub fn delegate(mut self) -> Field {
        self.delegate = true;
        self.required = true;
        self
    }

    /// The records chosen have no company or the company of this record.
    pub fn check_company(mut self) -> Field {
        self.check_company = true;
        self
    }

    /// Only these records can be chosen. `this("x")` in it stands for a field of this record. A record that stops
    /// being one of these stays where it was chosen.
    pub fn limit_to(mut self, domain: Domain) -> Field {
        self.limit = Some(domain);
        self
    }

    /// Only users in one of these groups see it. With an empty list only code in `sudo` does.
    pub fn groups(mut self, groups: &[&str]) -> Field {
        self.groups = Some(groups.iter().map(|group| group.to_string()).collect());
        self
    }

    /// Changes are written to the history of the record.
    pub fn tracked(mut self) -> Field {
        self.tracked = true;
        self
    }

    /// Makes searches for one exact value quick. Relations and choices are always indexed.
    pub fn indexed(mut self) -> Field {
        self.indexed = true;
        self
    }

    /// The number of digits after the point, up to 6.
    pub fn digits(mut self, digits: usize) -> Field {
        if let Kind::Dec { .. } = self.kind {
            self.kind = Kind::Dec {
                digits: digits.min(6),
            };
        }
        self
    }

    /// How many digits after the point people read, such as those of an average. The record keeps all of them.
    pub fn shown_digits(mut self, digits: usize) -> Field {
        self.shown = Some(digits);
        self
    }

    pub fn add_options(mut self, more: &[(&str, &str)]) -> Field {
        if let Kind::Choice(options) = &mut self.kind {
            let new = more
                .iter()
                .map(|(key, label)| (key.to_string(), label.to_string()));
            options.extend(new);
        }
        self
    }
}

//! Conditions on records. Searches, access rules and the choices of a field all use these.

use crate::def::Access;
use crate::value::Value;
use mbase::{Date, DateTime, Dec};

#[derive(Debug, Clone, PartialEq)]
pub enum Domain {
    All,
    Nothing,
    Not(Box<Domain>),
    And(Vec<Domain>),
    Or(Vec<Domain>),
    Test {
        path: String,
        op: Op,
        value: Operand,
    },
    /// One of the records at `path` meets `inside`.
    Exists {
        path: String,
        inside: Box<Domain>,
    },
    /// The user may do this to the record at `path`.
    Allowed {
        path: String,
        access: Access,
    },
    /// `trusted`.
    Trusted(Box<Domain>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    In,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    /// As `mbase::text::Needle` finds it, which includes initial consonants.
    Contains,
    StartsWith,
    /// The record or one below it in its tree.
    Under,
    /// The record or one above it in its tree.
    Above,
}

/// The right side of a condition.
#[derive(Debug, Clone, PartialEq)]
pub enum Operand {
    Value(Value),
    OneOf(Vec<Value>),
    Me,
    MyCompany,
    MyCompanies,
    Today,
    Now,
    /// A field of the record that holds the relation, for `Field::limit_to`.
    This(String),
}

pub fn me() -> Operand {
    Operand::Me
}

pub fn my_company() -> Operand {
    Operand::MyCompany
}

pub fn my_companies() -> Operand {
    Operand::MyCompanies
}

pub fn today() -> Operand {
    Operand::Today
}

pub fn now() -> Operand {
    Operand::Now
}

pub fn this(field: &str) -> Operand {
    Operand::This(field.to_string())
}

/// The field at the end of a path such as `partner_id.country_id.code`.
#[derive(Debug, Clone)]
pub struct Path(String);

pub fn field(path: &str) -> Path {
    Path(path.to_string())
}

/// In the path of a one2many or many2many, a condition holds if one of the records meets it, and its opposite (`ne`,
/// `not_in`) if none does. To have one record meet several conditions, put them in `any`.
impl Path {
    pub fn eq<V: Into<Operand>>(self, value: V) -> Domain {
        self.test(Op::In, value)
    }

    /// Exactly what `eq` isn't, so empty fields are included.
    pub fn ne<V: Into<Operand>>(self, value: V) -> Domain {
        self.eq(value).negate()
    }

    pub fn is_in<V: Into<Operand>>(self, values: V) -> Domain {
        self.test(Op::In, values)
    }

    pub fn not_in<V: Into<Operand>>(self, values: V) -> Domain {
        self.is_in(values).negate()
    }

    pub fn lt<V: Into<Operand>>(self, value: V) -> Domain {
        self.test(Op::Less, value)
    }

    pub fn le<V: Into<Operand>>(self, value: V) -> Domain {
        self.test(Op::LessOrEqual, value)
    }

    pub fn gt<V: Into<Operand>>(self, value: V) -> Domain {
        self.test(Op::Greater, value)
    }

    pub fn ge<V: Into<Operand>>(self, value: V) -> Domain {
        self.test(Op::GreaterOrEqual, value)
    }

    /// On a many2one, looks in the titles of the records.
    pub fn contains(self, text: &str) -> Domain {
        self.test(Op::Contains, text)
    }

    pub fn starts_with(self, text: &str) -> Domain {
        self.test(Op::StartsWith, text)
    }

    pub fn is_empty(self) -> Domain {
        self.test(Op::In, Value::Null)
    }

    pub fn is_set(self) -> Domain {
        self.is_empty().negate()
    }

    pub fn child_of<V: Into<Operand>>(self, value: V) -> Domain {
        self.test(Op::Under, value)
    }

    pub fn parent_of<V: Into<Operand>>(self, value: V) -> Domain {
        self.test(Op::Above, value)
    }

    pub fn any(self, inside: Domain) -> Domain {
        Domain::Exists {
            path: self.0,
            inside: Box::new(inside),
        }
    }

    pub fn none(self, inside: Domain) -> Domain {
        self.any(inside).negate()
    }

    /// The user may do this to the record behind the relation. A line follows its document this way.
    pub fn allows(self, access: Access) -> Domain {
        Domain::Allowed {
            path: self.0,
            access,
        }
    }

    fn test<V: Into<Operand>>(self, op: Op, value: V) -> Domain {
        Domain::Test {
            path: self.0,
            op,
            value: value.into(),
        }
    }
}

impl Domain {
    /// A chain of these stays flat, so a loop may add as many conditions as it likes.
    pub fn and(self, other: Domain) -> Domain {
        match (self, other) {
            (Domain::And(mut parts), Domain::And(more)) => {
                parts.extend(more);
                Domain::And(parts)
            }
            (Domain::And(mut parts), one) | (one, Domain::And(mut parts)) => {
                parts.push(one);
                Domain::And(parts)
            }
            (one, other) => Domain::And(vec![one, other]),
        }
    }

    pub fn or(self, other: Domain) -> Domain {
        match (self, other) {
            (Domain::Or(mut parts), Domain::Or(more)) => {
                parts.extend(more);
                Domain::Or(parts)
            }
            (Domain::Or(mut parts), one) | (one, Domain::Or(mut parts)) => {
                parts.push(one);
                Domain::Or(parts)
            }
            (one, other) => Domain::Or(vec![one, other]),
        }
    }

    /// The exact opposite, for empty fields too.
    pub fn negate(self) -> Domain {
        match self {
            Domain::Not(inner) => *inner,
            other => Domain::Not(Box::new(other)),
        }
    }

    /// For a condition that the program itself has set: it may be on fields that `Field::groups` hides from the user. Without
    /// this, a search by such a field is refused, or the user would find out by it what is in there. Records that the user
    /// may not read stay out of reach.
    pub fn trusted(self) -> Domain {
        match self {
            Domain::All | Domain::Nothing | Domain::Trusted(_) => self,
            other => Domain::Trusted(Box::new(other)),
        }
    }

    /// Whether a condition outside of `any` is on this very field.
    pub(crate) fn mentions(&self, name: &str) -> bool {
        match self {
            Domain::Not(inner) | Domain::Trusted(inner) => inner.mentions(name),
            Domain::And(parts) | Domain::Or(parts) => parts.iter().any(|part| part.mentions(name)),
            Domain::Test { path, .. } => path.as_str() == name,
            _ => false,
        }
    }
}

/// `company_id` is one of the companies that the user works in.
pub fn in_my_companies() -> Domain {
    field("company_id").is_in(my_companies())
}

/// The same, or it is empty and the record belongs to all.
pub fn in_my_companies_or_shared() -> Domain {
    in_my_companies().or(field("company_id").is_empty())
}

macro_rules! operand_from {
    ($($kind:ty),*) => {
        $(impl From<$kind> for Operand {
            fn from(value: $kind) -> Operand {
                Operand::Value(Value::from(value))
            }
        })*
    };
}

operand_from!(
    bool,
    i32,
    i64,
    usize,
    Dec,
    &str,
    String,
    &String,
    Date,
    DateTime,
    Option<i64>,
    Option<Date>
);

impl From<Value> for Operand {
    fn from(value: Value) -> Operand {
        Operand::Value(value)
    }
}

impl From<Vec<i64>> for Operand {
    fn from(ids: Vec<i64>) -> Operand {
        Operand::OneOf(ids.into_iter().map(Value::Int).collect())
    }
}

impl From<&[i64]> for Operand {
    fn from(ids: &[i64]) -> Operand {
        Operand::OneOf(ids.iter().map(|id| Value::Int(*id)).collect())
    }
}

impl<const N: usize> From<[&str; N]> for Operand {
    fn from(texts: [&str; N]) -> Operand {
        Operand::OneOf(texts.iter().map(|text| Value::from(*text)).collect())
    }
}

impl From<Vec<String>> for Operand {
    fn from(texts: Vec<String>) -> Operand {
        Operand::OneOf(texts.into_iter().map(Value::Text).collect())
    }
}

impl<const N: usize> From<[i64; N]> for Operand {
    fn from(ids: [i64; N]) -> Operand {
        Operand::OneOf(ids.iter().map(|id| Value::Int(*id)).collect())
    }
}

impl From<Vec<Value>> for Operand {
    fn from(values: Vec<Value>) -> Operand {
        Operand::OneOf(values)
    }
}

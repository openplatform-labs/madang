use crate::domain::Domain;
use mbase::{Date, Error, Res};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Access {
    Create,
    Read,
    Update,
    Delete,
}

impl Access {
    pub(crate) const ALL: [Access; 4] =
        [Access::Create, Access::Read, Access::Update, Access::Delete];

    pub(crate) fn letter(&self) -> char {
        match self {
            Access::Create => 'c',
            Access::Read => 'r',
            Access::Update => 'u',
            Access::Delete => 'd',
        }
    }

    /// The field of `ir.access` that says whether a rule covers it.
    pub(crate) fn column(&self) -> &'static str {
        match self {
            Access::Create => "can_create",
            Access::Read => "can_read",
            Access::Update => "can_update",
            Access::Delete => "can_delete",
        }
    }

    pub(crate) fn verb(&self) -> &'static str {
        match self {
            Access::Create => "만들",
            Access::Read => "볼",
            Access::Update => "고칠",
            Access::Delete => "삭제할",
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct GroupSpec {
    pub code: String,
    pub label: String,
    pub implies: Vec<String>,
}

/// One declared access rule. With a group it grants, without one it limits everybody.
#[derive(Debug, Clone)]
pub(crate) struct RuleSpec {
    pub key: String,
    pub model: String,
    pub group: Option<String>,
    pub letters: String,
    pub domain: Domain,
}

/// A numbering such as `S00042` or `INV/2026/0007`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sequence {
    pub(crate) code: String,
    pub(crate) label: String,
    pub(crate) prefix: String,
    pub(crate) padding: i64,
    pub(crate) yearly: bool,
}

impl Sequence {
    /// `prefix` may contain `{year}`, `{yy}`, `{month}` and `{day}`.
    pub fn new(code: &str, label: &str, prefix: &str) -> Sequence {
        Sequence {
            code: code.to_string(),
            label: label.to_string(),
            prefix: prefix.to_string(),
            padding: 5,
            yearly: false,
        }
    }

    pub fn padding(mut self, digits: i64) -> Sequence {
        self.padding = digits;
        self
    }

    /// Starts again from 1 each year.
    pub fn yearly(mut self) -> Sequence {
        self.yearly = true;
        self
    }
}

pub(crate) fn numbered(prefix: &str, padding: i64, number: i64, date: Date) -> Res<String> {
    let year = format!("{:04}", date.year());
    let filled = prefix
        .replace("{year}", &year)
        .replace("{yy}", year.get(2..).unwrap_or(""))
        .replace("{month}", &format!("{:02}", date.month()))
        .replace("{day}", &format!("{:02}", date.day()));
    if filled.contains('{') {
        return Err(Error::Invalid(format!(
            "번호 머리말의 표시를 알 수 없습니다: {prefix}"
        )));
    }
    let width = usize::try_from(padding.clamp(0, 18)).unwrap_or(0);
    Ok(format!("{filled}{number:0>width$}"))
}

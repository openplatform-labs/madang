use super::inside::owned;

/// An entry of the command line. Lists, reports, new documents and records are there by themselves; this is for a place
/// with a name of its own, such as "연체 미수금".
#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    pub id: String,
    pub label: String,
    /// An address, such as `list/account.invoice?facets=late`.
    pub location: String,
    pub detail: String,
    pub groups: Vec<String>,
}

impl Command {
    pub fn go(id: &str, label: &str, location: &str) -> Command {
        Command {
            id: id.to_string(),
            label: label.to_string(),
            location: location.to_string(),
            detail: String::new(),
            groups: Vec::new(),
        }
    }

    pub fn detail(mut self, text: &str) -> Command {
        self.detail = text.to_string();
        self
    }

    pub fn groups(mut self, groups: &[&str]) -> Command {
        self.groups = owned(groups);
        self
    }
}

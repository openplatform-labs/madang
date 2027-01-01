//! What people may have the program do when somebody changes a record: tell others, or give them something to do. They
//! write the rules as records of a model that a module declares for it. Nothing else can be done by a rule.

/// A model whose changes rules may watch, and the model of these rules. `build` asks for everything that is named here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Automation {
    /// The records that are watched. It keeps a history.
    pub model: String,
    /// The model of the rules, with the fields of `Automation::FIELDS` and one for each of the following.
    pub rules: String,
    /// The relation from a watched record to what its rules belong to, such as the project of a task. The rules lead there
    /// with `scope_id`.
    pub scope: String,
    /// Tracked fields: a rule waits for one of them to change. Of a choice it also says to what.
    pub watches: Vec<String>,
    /// The ways from a watched record to users. A rule says which of them are meant.
    pub people: Vec<String>,
    /// Whether the rules run. Those of a module that is switched off only stay.
    pub is_on: bool,
}

impl Automation {
    pub const SCOPE: &'static str = "scope_id";
    /// Those that every model of rules has.
    pub const FIELDS: [&'static str; 13] = [
        "name",
        Automation::SCOPE,
        "is_on",
        "cause",
        "does",
        "to_followers",
        "person_id",
        "what",
        "days",
        "author_id",
        "problem",
        "problem_on",
        "failed_id",
    ];

    /// The field with the value that a watched choice has to get.
    pub fn value_field(watched: &str) -> String {
        format!("when_{watched}")
    }

    /// The field that says whether these people are meant.
    pub fn person_field(path: &str) -> String {
        format!("to_{}", path.replace('.', "_"))
    }
}

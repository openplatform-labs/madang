use super::inside::Cursor;
use super::param::Param;
use crate::a2ui::DialogSize;
use mbase::Res;
use mkernel::{Domain, Tx, Vals};

/// Questions before an action. It opens from a button that `asks` for it, or because an action returned
/// `Outcome::Dialog` with its name.
#[derive(Debug, Clone)]
pub struct DialogView {
    pub name: String,
    pub title: String,
    /// See `title_when`.
    pub titles: Vec<(Domain, String)>,
    /// The model of the records that it is about.
    pub model: String,
    pub note: String,
    /// The note if it is about several records.
    pub note_for_many: String,
    pub size: DialogSize,
    pub params: Vec<Param>,
    pub prefill: Option<PrefillFn>,
    /// The last one is emphasised. "돌아가기" is always there.
    pub buttons: Vec<DialogButton>,
    pub(super) cursor: Cursor,
    pub(super) problems: Vec<String>,
}

/// Gets the records and the arguments of `Outcome::Dialog`, and gives the values to start with.
pub type PrefillFn = fn(&mut Tx, &[i64], &Vals) -> Res<Vals>;

/// Runs an action of the model with the answers. Arguments of `Outcome::Dialog` that no param has reach the action too.
#[derive(Debug, Clone, PartialEq)]
pub struct DialogButton {
    pub action: String,
    pub label: String,
}

impl DialogView {
    pub fn new(name: &str, title: &str, model: &str) -> DialogView {
        DialogView {
            name: name.to_string(),
            title: title.to_string(),
            titles: Vec::new(),
            model: model.to_string(),
            note: String::new(),
            note_for_many: String::new(),
            size: DialogSize::Medium,
            params: Vec::new(),
            prefill: None,
            buttons: Vec::new(),
            cursor: Cursor::default(),
            problems: Vec::new(),
        }
    }

    /// Another title if this holds for all records that it is about. The first that fits counts.
    pub fn title_when(mut self, condition: Domain, title: &str) -> DialogView {
        self.titles.push((condition.trusted(), title.to_string()));
        self
    }

    pub fn note(mut self, note: &str) -> DialogView {
        self.note = note.to_string();
        self
    }

    /// The note if it is about several records.
    pub fn note_for_many(mut self, note: &str) -> DialogView {
        self.note_for_many = note.to_string();
        self
    }

    pub fn size(mut self, size: DialogSize) -> DialogView {
        self.size = size;
        self
    }

    pub fn after(mut self, name: &str) -> DialogView {
        self.problems.extend(self.cursor.go(name));
        self
    }

    pub fn param(mut self, param: Param) -> DialogView {
        self.cursor.insert(&mut self.params, param);
        self
    }

    pub fn prefill(mut self, prefill: PrefillFn) -> DialogView {
        self.prefill = Some(prefill);
        self
    }

    pub fn run(mut self, action: &str, label: &str) -> DialogView {
        self.buttons.push(DialogButton {
            action: action.to_string(),
            label: label.to_string(),
        });
        self
    }
}

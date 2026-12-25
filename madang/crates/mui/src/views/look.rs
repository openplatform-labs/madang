use crate::a2ui::{Icon, StageIcon, Tone};
use mkernel::Domain;

/// A stage of the work on the left rail. The lists and reports that name it stand below it.
#[derive(Debug, Clone, PartialEq)]
pub struct StageDef {
    pub key: String,
    pub label: String,
    pub icon: StageIcon,
}

/// Lists and reports of a stage that fold together under a label, for a stage with more of them than a glance takes in.
/// They name the key of the group instead of that of the stage.
#[derive(Debug, Clone, PartialEq)]
pub struct StageGroup {
    pub key: String,
    pub stage: String,
    pub label: String,
}

/// How the button of an action looks, wherever it stands. The label and the question before it runs come from the
/// `Action` of the model.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Button {
    pub icon: Option<Icon>,
    pub is_danger: bool,
    /// The dialog that opens first. It runs the action itself.
    pub asks: Option<String>,
    /// Other words than those of the action on records for which the condition holds. The first that fits counts.
    pub labels: Vec<(Domain, String)>,
}

impl Button {
    pub fn new() -> Button {
        Button::default()
    }

    pub fn icon(mut self, icon: Icon) -> Button {
        self.icon = Some(icon);
        self
    }

    /// For what can't be taken back.
    pub fn danger(mut self) -> Button {
        self.is_danger = true;
        self
    }

    /// Opens this dialog instead of running the action at once.
    pub fn asks(mut self, dialog: &str) -> Button {
        self.asks = Some(dialog.to_string());
        self
    }

    /// The same action is another thing for some records: to pay is to get money for an invoice, and to give it for a bill.
    pub fn label_when(mut self, condition: Domain, label: &str) -> Button {
        self.labels.push((condition, label.to_string()));
        self
    }
}

/// The tones of the options of a choice field, the same on every screen. An option that isn't here is neutral.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ToneTable {
    pub tones: Vec<(String, Tone)>,
}

impl ToneTable {
    pub fn new(tones: &[(&str, Tone)]) -> ToneTable {
        ToneTable {
            tones: tones
                .iter()
                .map(|(option, tone)| (option.to_string(), *tone))
                .collect(),
        }
    }

    pub fn of(&self, option: &str) -> Tone {
        let found = self.tones.iter().find(|(name, _)| name == option);
        found.map(|(_, tone)| *tone).unwrap_or_default()
    }
}

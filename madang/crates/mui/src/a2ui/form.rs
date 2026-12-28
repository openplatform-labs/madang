//! What a form and a dialog consist of.

use super::event::Event;
use super::props::components;
use super::shape::{Line, LineCell, LineColumn, Ref, SelectOption, TotalRow};
use super::ui::Id;
use super::value::{At, Flag, Named, Text, Wire};
use super::word::{DialogSize, Icon, InputKind, Variant};
use mbase::Json;

components! {
    /// The value is text, also for numbers and dates, and a `bool` for `InputKind::Check`.
    InputField = "InputField" (L label: Text = "label", V value: InputAt = "value") {
        kind: InputKind = "kind",
        /// Where the browser gets the value of `InputKind::Download`.
        source: String = "source",
        options: At<Vec<SelectOption>> = "options",
        suffix: Text = "suffix",
        digits: usize = "digits",
        placeholder: Text = "placeholder",
        help: Text = "help",
        required: Flag = "required",
        readonly: Flag = "readonly",
        error: Text = "error",
        wide: bool = "wide",
        on_change: Event = "onChange",
    }
    /// `source` says where to search, see `crate::source::Source`.
    RecordPicker = "RecordPicker" (L label: Text = "label", S source: String = "source", V value: PickAt = "value") {
        multiple: bool = "multiple",
        placeholder: Text = "placeholder",
        help: Text = "help",
        required: Flag = "required",
        readonly: Flag = "readonly",
        error: Text = "error",
        wide: bool = "wide",
        on_change: Event = "onChange",
    }
    /// `title_field` is the column that holds the text of a section or a note.
    LineItems = "LineItems" (C columns: Vec<LineColumn> = "columns", L lines: At<Vec<Line>> = "lines", T title_field: String = "titleField") {
        /// The cells of a line that the user adds.
        new_line: Named<LineCell> = "newLine",
        readonly: Flag = "readonly",
        can_add: Flag = "canAdd",
        can_remove: Flag = "canRemove",
        can_reorder: Flag = "canReorder",
        /// A line can be split into two, unless it is `fixed`.
        can_split: bool = "canSplit",
        sections: bool = "sections",
        empty_text: Text = "emptyText",
        error: Text = "error",
        on_change: Event = "onChange",
    }
    Totals = "Totals" (R rows: At<Vec<TotalRow>> = "rows") {
        note: Text = "note",
    }
    /// The bar with "저장" at the bottom of a form.
    ActionBar = "ActionBar" (C children: Vec<Id> = "children") {
        text: Text = "text",
        visible: Flag = "visible",
    }
    ActionButton = "ActionButton" (L label: Text = "label", E action: Event = "action") {
        icon: Icon = "icon",
        variant: Variant = "variant",
        disabled: Flag = "disabled",
        /// Why it is disabled.
        reason: Text = "reason",
        /// Asked before the event is sent.
        confirm: Text = "confirm",
    }
    /// The root of the `dialog` surface, and of no other. The last button stands at the right end.
    Dialog = "Dialog" (T title: Text = "title", A actions: Vec<Id> = "actions", E on_close: Event = "onClose") {
        note: Text = "note",
        size: DialogSize = "size",
        child: Id = "child",
    }
}

/// Where the value of an `InputField` is.
#[derive(Debug, Clone, PartialEq)]
pub struct InputAt(Json);

impl From<At<String>> for InputAt {
    fn from(at: At<String>) -> InputAt {
        InputAt(at.json())
    }
}

impl From<At<bool>> for InputAt {
    fn from(at: At<bool>) -> InputAt {
        InputAt(at.json())
    }
}

impl Wire for InputAt {
    fn json(&self) -> Json {
        self.0.clone()
    }
}

/// Where the value of a `RecordPicker` is: one record, or a list if it is `multiple`.
#[derive(Debug, Clone, PartialEq)]
pub struct PickAt(Json);

impl From<At<Ref>> for PickAt {
    fn from(at: At<Ref>) -> PickAt {
        PickAt(at.json())
    }
}

impl From<At<Vec<Ref>>> for PickAt {
    fn from(at: At<Vec<Ref>>) -> PickAt {
        PickAt(at.json())
    }
}

impl Wire for PickAt {
    fn json(&self) -> Json {
        self.0.clone()
    }
}

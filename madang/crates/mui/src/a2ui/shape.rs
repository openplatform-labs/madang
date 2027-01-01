//! The values that components find in the data model. `docs/CATALOG.md` describes each by the same name.

use super::value::{Named, Wire};
use super::word::{
    CellKind, CommandKind, EntryKind, LineCellKind, LineKind, StageIcon, StepStatus, Tone,
    TotalKind, Width,
};
use mbase::{Dec, Json};

/// Writes a type with its JSON. Fields after `;` are left out if they are blank.
macro_rules! shapes {
    ($(
        $(#[$doc:meta])*
        $name:ident {
            $($(#[$must_doc:meta])* $must:ident: $must_type:ty = $must_key:literal),+ ;
            $($(#[$may_doc:meta])* $may:ident: $may_type:ty = $may_key:literal),*
        }
    )*) => {
        $(
            $(#[$doc])*
            #[derive(Debug, Clone, PartialEq, Default)]
            pub struct $name {
                $($(#[$must_doc])* pub $must: $must_type,)+
                $($(#[$may_doc])* pub $may: $may_type,)*
            }

            impl Wire for $name {
                fn json(&self) -> Json {
                    let fields = [
                        $(Some(($must_key, self.$must.json())),)+
                        $((!self.$may.is_blank()).then(|| ($may_key, self.$may.json())),)*
                    ];
                    Json::obj(fields.into_iter().flatten().collect())
                }
            }
        )*
    };
}

shapes! {
    /// Another record. Both are empty if there is none.
    Ref { id: String = "id", label: String = "label"; }
    /// An option of a select, and a way to group a list.
    SelectOption {
        value: String = "value", label: String = "label";
        /// Of a state, for the mark that it has in a table to read.
        tone: Option<Tone> = "tone"
    }
    BadgeValue { text: String = "text"; tone: Tone = "tone" }
    RailItem {
        id: String = "id", label: String = "label", icon: StageIcon = "icon", location: String = "location";
        count: usize = "count", children: Vec<RailEntry> = "children"
    }
    RailLeaf { id: String = "id", label: String = "label", location: String = "location"; count: usize = "count" }
    RailGroup { id: String = "id", label: String = "label", children: Vec<RailLeaf> = "children"; count: usize = "count" }
    /// The browser shows it whenever the id changes.
    ShellNotice { id: String = "id", text: String = "text"; tone: Tone = "tone" }
    Fact { label: String = "label", value: String = "value"; location: String = "location" }
    Crumb { label: String = "label", location: String = "location"; }
    Stage {
        value: String = "value", label: String = "label";
        /// Not on the usual way, such as "취소". Shown only while it is the current one.
        off: bool = "off"
    }
    RelatedItem { id: String = "id", label: String = "label", count: usize = "count"; }
    FlowStep {
        id: String = "id", label: String = "label", status: StepStatus = "status", docs: Vec<FlowDoc> = "docs";
        hint: String = "hint"
    }
    FlowDoc {
        id: String = "id", title: String = "title", state: BadgeValue = "state";
        amount: String = "amount", date: String = "date", location: String = "location", current: bool = "current"
    }
    Facet { id: String = "id", label: String = "label"; group: String = "group", count: Option<usize> = "count" }
    TableColumn {
        field: String = "field", label: String = "label";
        kind: CellKind = "type", sortable: bool = "sortable", hide_narrow: bool = "hideNarrow",
        unit_of: String = "unitOf"
    }
    TableRow { id: String = "id", cells: Named<Cell> = "cells"; tone: Option<Tone> = "tone" }
    TableGroup {
        key: String = "key", label: String = "label", count: usize = "count";
        totals: Named<String> = "totals",
        /// Only for a group that is open.
        rows: Vec<TableRow> = "rows"
    }
    BoardColumn {
        id: String = "id", label: String = "label", count: usize = "count", cards: Vec<BoardCard> = "cards";
        total: String = "total", locked: bool = "locked", folded: bool = "folded", location: String = "location"
    }
    BoardCard {
        id: String = "id", title: String = "title";
        sub: String = "sub", amount: String = "amount", note: String = "note", badges: Vec<BadgeValue> = "badges",
        locked: bool = "locked"
    }
    LineColumn {
        field: String = "field", label: String = "label";
        kind: LineCellKind = "kind", width: Width = "width", readonly: bool = "readonly", required: bool = "required",
        source: String = "source", digits: Option<usize> = "digits", options: Vec<SelectOption> = "options",
        placeholder: String = "placeholder",
        /// Stands below the table.
        help: String = "help",
        /// Of the form that a name leads to on a page to read, such as `form/res.partner`.
        opens: String = "opens",
        screen_only: bool = "screenOnly"
    }
    Line {
        /// The id of a saved record, or one that starts with `new_`.
        id: String = "id", cells: Named<LineCell> = "cells";
        kind: LineKind = "kind", readonly: Vec<String> = "readonly",
        /// Can neither be removed nor split.
        fixed: bool = "fixed",
        errors: Named<String> = "errors",
        /// What a barcode scanner may read for this line.
        codes: Vec<String> = "codes",
        /// There is one of it, so scanning a code puts a 1 in its empty number.
        single: bool = "single",
        /// The id of the line that this one was split from.
        of: String = "of"
    }
    TotalRow { label: String = "label", value: String = "value"; kind: TotalKind = "kind" }
    /// Every series has as many points and texts as there are categories.
    ChartData { categories: Vec<ChartCategory> = "categories", series: Vec<ChartSeries> = "series"; }
    ChartCategory { id: String = "id", label: String = "label"; }
    ChartSeries {
        id: String = "id", label: String = "label", points: Vec<Dec> = "points", texts: Vec<String> = "texts";
    }
    /// Every day is `2026-12-31`, and both ends belong to it.
    GanttData {
        from: String = "from", until: String = "until", today: String = "today", rows: Vec<GanttRow> = "rows";
        /// What the two days are called.
        start_label: String = "startLabel", end_label: String = "endLabel"
    }
    GanttRow {
        id: String = "id", label: String = "label";
        group: String = "group", depth: Option<usize> = "depth",
        /// With one of them the bar is that day, and without both there is none.
        start: String = "start", end: String = "end",
        percent: Option<Dec> = "percent",
        /// The same in words.
        text: String = "text",
        tone: Option<Tone> = "tone", badge: String = "badge",
        /// It covers those below it.
        sum: bool = "sum",
        /// Somebody has chosen the day, so what comes before it doesn't move it.
        fixed: bool = "fixed",
        after: Vec<String> = "after",
        /// Stands behind the bar.
        note: String = "note",
        locked: bool = "locked"
    }
    /// `label` is what the day is called, such as "마감일".
    CalendarData { today: String = "today", label: String = "label", rows: Vec<CalendarItem> = "rows"; }
    CalendarItem {
        id: String = "id", label: String = "label";
        /// Without one it stands beside the month.
        day: String = "day",
        note: String = "note", badges: Vec<BadgeValue> = "badges", tone: Option<Tone> = "tone", locked: bool = "locked"
    }
    WorkItem {
        id: String = "id", title: String = "title", location: String = "location";
        sub: String = "sub", amount: String = "amount", due: Option<BadgeValue> = "due",
        action: Option<WorkAction> = "action"
    }
    WorkAction { id: String = "id", label: String = "label"; }
    TimelineEntry {
        id: String = "id", kind: EntryKind = "kind", at: String = "at";
        author: String = "author", text: String = "text", changes: Vec<Change> = "changes",
        /// Of what was said with somebody outside: who that is, and what became of a letter to them.
        other: String = "other", subject: String = "subject", state: Option<BadgeValue> = "state",
        reason: String = "reason",
        /// Whether the user has to say if it went.
        undecided: bool = "undecided",
        /// Whether the user has to say if an answer belongs here.
        held: bool = "held"
    }
    Change { label: String = "label", from: String = "from", to: String = "to"; }
    /// Something that somebody has to do about the document.
    TodoEntry {
        id: String = "id", text: String = "text", who: String = "who";
        due: Option<BadgeValue> = "due",
        /// When it was closed, by whom and how. Empty while it is open.
        over: String = "over",
        may_finish: bool = "mayFinish", may_drop: bool = "mayDrop"
    }
    /// A text that a machine has written because the user asked for it.
    DraftEntry {
        id: String = "id", ask: String = "ask", at: String = "at";
        text: String = "text",
        /// What it was written from.
        basis: String = "basis",
        /// As long as there is no text.
        state: Option<BadgeValue> = "state", reason: String = "reason"
    }
    RecordHit { id: String = "id", label: String = "label"; detail: String = "detail" }
    CommandHit { id: String = "id", label: String = "label", kind: CommandKind = "kind"; detail: String = "detail" }
}

/// What stands below a stage.
#[derive(Debug, Clone, PartialEq)]
pub enum RailEntry {
    Leaf(RailLeaf),
    /// Folded, unless the screen that is open belongs to it.
    Group(RailGroup),
}

impl Wire for RailEntry {
    fn json(&self) -> Json {
        match self {
            RailEntry::Leaf(leaf) => leaf.json(),
            RailEntry::Group(group) => group.json(),
        }
    }
}

/// A cell of a table. Text is ready to be shown.
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Text(String),
    Check(bool),
    Badges(Vec<BadgeValue>),
}

impl Wire for Cell {
    fn json(&self) -> Json {
        match self {
            Cell::Text(text) => text.json(),
            Cell::Check(check) => check.json(),
            Cell::Badges(badges) => badges.json(),
        }
    }
}

/// A cell of a line, as the kind of its column wants it.
#[derive(Debug, Clone, PartialEq)]
pub enum LineCell {
    Text(String),
    /// Empty, or a number as it is edited.
    Number(Option<Dec>),
    Check(bool),
    Record(Ref),
    Records(Vec<Ref>),
}

impl Wire for LineCell {
    fn json(&self) -> Json {
        match self {
            LineCell::Text(text) => text.json(),
            LineCell::Number(None) => Json::from(""),
            LineCell::Number(Some(number)) => number.json(),
            LineCell::Check(check) => check.json(),
            LineCell::Record(record) => record.json(),
            LineCell::Records(records) => records.json(),
        }
    }
}

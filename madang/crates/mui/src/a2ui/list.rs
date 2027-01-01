//! Lists, boards, charts and the tiles of the home screen.

use super::event::Event;
use super::props::components;
use super::shape::{
    BoardColumn, CalendarData, ChartData, Facet, GanttData, SelectOption, TableColumn, TableGroup,
    TableRow, WorkItem,
};
use super::ui::Id;
use super::value::{At, Flag, Named, Number, Text};
use super::word::{ChartKind, Mode};
use mbase::Dec;

components! {
    FilterBar = "FilterBar" (Q query: At<String> = "query", E on_query: Event = "onQuery") {
        placeholder: Text = "placeholder",
        facets: At<Vec<Facet>> = "facets",
        selected: At<Vec<String>> = "selected",
        group_options: At<Vec<SelectOption>> = "groupOptions",
        group_by: At<String> = "groupBy",
        /// The same place as the offset of the table: a new condition starts at the first page.
        offset: At<usize> = "offset",
        views: Vec<Mode> = "views",
        view: Mode = "view",
        on_view: Event = "onView",
    }
    DataTable = "DataTable" (C columns: Vec<TableColumn> = "columns") {
        rows: At<Vec<TableRow>> = "rows",
        /// If there is a list at this place, the table shows it and not `rows`.
        groups: At<Vec<TableGroup>> = "groups",
        open_groups: At<Vec<String>> = "openGroups",
        totals: At<Named<String>> = "totals",
        selectable: bool = "selectable",
        selection: At<Vec<String>> = "selection",
        bulk_actions: Vec<Id> = "bulkActions",
        /// `date desc`, or empty.
        sort: At<String> = "sort",
        offset: At<usize> = "offset",
        limit: Number = "limit",
        total: Number = "total",
        empty_text: Text = "emptyText",
        empty_action: Id = "emptyAction",
        on_open: Event = "onOpen",
        on_query: Event = "onQuery",
    }
    Board = "Board" (C columns: At<Vec<BoardColumn>> = "columns") {
        can_move: Flag = "canMove",
        empty_text: Text = "emptyText",
        on_open: Event = "onOpen",
        on_move: Event = "onMove",
    }
    /// Buttons that give several answers of a report at once, which it adds as `set`.
    PeriodBar = "PeriodBar" (C choices: At<Vec<SelectOption>> = "choices", E on_select: Event = "onSelect") {
        value: At<String> = "value",
        before: At<SelectOption> = "before",
        after: At<SelectOption> = "after",
    }
    /// At most five series. A donut shows the first one only.
    Chart = "Chart" (K kind: ChartKind = "kind", T title: Text = "title", D data: At<ChartData> = "data") {
        note: Text = "note",
        stacked: bool = "stacked",
        empty_text: Text = "emptyText",
        on_select: Event = "onSelect",
    }
    /// What has a start and an end, on one line each.
    Gantt = "Gantt" (D data: At<GanttData> = "data") {
        empty_text: Text = "emptyText",
        /// Lines without a day stand beside the others.
        aside: bool = "aside",
        can_move: Flag = "canMove",
        on_open: Event = "onOpen",
        on_move: Event = "onMove",
    }
    /// What has a day, month by month.
    Calendar = "Calendar" (D data: At<CalendarData> = "data") {
        empty_text: Text = "emptyText",
        can_move: Flag = "canMove",
        on_open: Event = "onOpen",
        on_move: Event = "onMove",
    }
    WorkQueue = "WorkQueue" (T title: Text = "title", C count: Number = "count", I items: At<Vec<WorkItem>> = "items") {
        location: Text = "location",
        empty_text: Text = "emptyText",
        on_action: Event = "onAction",
    }
    StatTile = "StatTile" (L label: Text = "label", V value: Text = "value") {
        note: Text = "note",
        /// The tone of the note.
        tone: Text = "tone",
        trend: At<Vec<Dec>> = "trend",
        location: Text = "location",
    }
}

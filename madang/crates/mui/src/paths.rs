//! Where things are in the data models. The code that builds a screen, the code that updates it and the code that reads
//! what the browser sends back all take the places from here.

use crate::a2ui::{
    At, BoardColumn, CalendarData, ChartData, Facet, GanttData, Named, RailItem, ShellNotice,
    TableGroup, TableRow, token,
};
use mbase::Json;

// The `shell` surface.

pub fn rail() -> At<Vec<RailItem>> {
    At::new("/rail")
}

pub fn company() -> At<String> {
    At::new("/company")
}

pub fn letterhead() -> At<String> {
    At::new("/letterhead")
}

pub fn user() -> At<String> {
    At::new("/user")
}

pub fn account() -> At<String> {
    At::new("/account")
}

pub fn elsewhere() -> At<String> {
    At::new("/elsewhere")
}

pub fn active() -> At<String> {
    At::new("/active")
}

pub fn location() -> At<String> {
    At::new("/location")
}

pub fn tab_title() -> At<String> {
    At::new("/title")
}

pub fn shell_notice() -> At<ShellNotice> {
    At::new("/notice")
}

// The home screen in `main`.

pub fn today() -> At<String> {
    At::new("/today")
}

/// `part` is `value`, `note`, `trend` or `location`.
pub fn stat<T>(id: &str, part: &str) -> At<T> {
    At::new(&format!("/stats/{}/{part}", token(id)))
}

/// `part` is `count` or `items`.
pub fn queue<T>(id: &str, part: &str) -> At<T> {
    At::new(&format!("/queues/{}/{part}", token(id)))
}

// The state of a list in `main`. All of it comes back with every event of the list, see `act`.

pub fn list_state() -> At<Json> {
    At::new("/list")
}

pub fn list_words() -> At<String> {
    At::new("/list/words")
}

pub fn list_facets() -> At<Vec<String>> {
    At::new("/list/facets")
}

pub fn list_group() -> At<String> {
    At::new("/list/group")
}

pub fn list_sort() -> At<String> {
    At::new("/list/sort")
}

pub fn list_offset() -> At<usize> {
    At::new("/list/offset")
}

pub fn list_open() -> At<Vec<String>> {
    At::new("/list/open")
}

pub fn list_selection() -> At<Vec<String>> {
    At::new("/list/selection")
}

// What a list shows.

pub fn facets() -> At<Vec<Facet>> {
    At::new("/facets")
}

pub fn rows() -> At<Vec<TableRow>> {
    At::new("/rows")
}

pub fn groups() -> At<Vec<TableGroup>> {
    At::new("/groups")
}

pub fn totals() -> At<Named<String>> {
    At::new("/totals")
}

pub fn total_count() -> At<usize> {
    At::new("/count")
}

pub fn board() -> At<Vec<BoardColumn>> {
    At::new("/board")
}

pub fn chart() -> At<ChartData> {
    At::new("/chart")
}

pub fn gantt() -> At<GanttData> {
    At::new("/gantt")
}

pub fn calendar() -> At<CalendarData> {
    At::new("/calendar")
}

// The answers for the params of a report in `main` and of a dialog in `dialog`.

pub fn answers() -> At<Json> {
    At::new("/answers")
}

pub fn answer<T>(param: &str) -> At<T> {
    At::new(&format!("/answers/{}", token(param)))
}

// A form in `main`. The browser relies on `/draft`, `/errors`, `/notice` and `/ui/dirty`.

/// The value of a field while it is edited. Lines are there by the name of their x2many.
pub fn draft<T>(path: &str) -> At<T> {
    At::new(&format!("/draft/{}", token(path)))
}

/// What the server has to get back with the next request: `form::draft::Kept`.
pub fn form_state() -> At<Json> {
    At::new("/form")
}

/// All errors of a form or a dialog. An empty `Named` clears them.
pub fn errors() -> At<Named<String>> {
    At::new("/errors")
}

pub fn error(path: &str) -> At<String> {
    At::new(&format!("/errors/{}", token(path)))
}

/// A message that stays on the page, in `main` and in `dialog`. Every screen with a form or a login has a place for it.
pub fn notice() -> At<String> {
    At::new("/notice")
}

/// The record that a question is about, in `dialog`.
pub fn subject() -> At<String> {
    At::new("/subject")
}

pub fn dirty() -> At<bool> {
    At::new("/ui/dirty")
}

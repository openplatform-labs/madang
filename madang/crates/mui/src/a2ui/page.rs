//! The frame of the application and the parts of a page.

use super::event::Event;
use super::props::components;
use super::shape::{
    BadgeValue, Crumb, DraftEntry, Fact, FlowStep, RailItem, RelatedItem, ShellNotice, Stage,
    TimelineEntry, TodoEntry,
};
use super::ui::Id;
use super::value::{At, Text};
use super::word::FieldKind;

components! {
    /// The root of the `shell` surface, and of no other.
    AppShell = "AppShell" (
        A company: Text = "company",
        B user: Text = "user",
        C rail: At<Vec<RailItem>> = "rail",
        D location: Text = "location",
        E on_command: Event = "onCommand",
        F on_logout: Event = "onLogout"
    ) {
        /// Where users change their own password.
        account: Text = "account",
        /// The address of the other channel of this program, and what the way there is called.
        elsewhere: Text = "elsewhere",
        elsewhere_label: Text = "elsewhereLabel",
        /// What stands beside the name of the company on paper, in lines.
        letterhead: Text = "letterhead",
        active: Text = "active",
        title: Text = "title",
        notice: At<ShellNotice> = "notice",
    }
    LoginCard = "LoginCard" (E on_login: Event = "onLogin") {
        company: Text = "company",
        error: Text = "error",
    }
    PageHeader = "PageHeader" (T title: Text = "title") {
        /// The kind of document, such as "견적".
        kind: Text = "kind",
        note: Text = "note",
        badge: At<BadgeValue> = "badge",
        amount: Text = "amount",
        amount_label: Text = "amountLabel",
        facts: At<Vec<Fact>> = "facts",
        crumbs: At<Vec<Crumb>> = "crumbs",
        /// The one button that a screen emphasises.
        primary: Id = "primary",
        actions: Vec<Id> = "actions",
    }
    StageTrack = "StageTrack" (S stages: At<Vec<Stage>> = "stages", V value: Text = "value") {
        on_select: Event = "onSelect",
    }
    /// What belongs to the record, each with its number. The event brings the id of the one that was pressed.
    RelatedLine = "RelatedLine" (R items: At<Vec<RelatedItem>> = "items", E on_open: Event = "onOpen") {}
    FlowStrip = "FlowStrip" (S steps: At<Vec<FlowStep>> = "steps") {}
    Section = "Section" (C children: Vec<Id> = "children") {
        title: Text = "title",
        note: Text = "note",
        /// From 1 to 4.
        columns: usize = "columns",
        /// The value of another input. The section shows only while it is the one in `shown_for`.
        shown_by: At<String> = "shownBy",
        shown_for: Text = "shownFor",
        /// Stays off the paper when somebody prints the page.
        screen_only: bool = "screenOnly",
    }
    Split = "Split" (M main: Id = "main", S side: Id = "side") {}
    /// A value that can't be edited.
    Field = "Field" (L label: Text = "label") {
        value: Text = "value",
        kind: FieldKind = "kind",
        tags: At<Vec<BadgeValue>> = "tags",
        /// The names of several records. A location may be empty.
        records: At<Vec<Crumb>> = "records",
        location: Text = "location",
        help: Text = "help",
        wide: bool = "wide",
        screen_only: bool = "screenOnly",
    }
    Badge = "Badge" (T text: Text = "text") {
        tone: Text = "tone",
    }
    /// Stays on the page. A short message goes to the `notice` of the shell.
    Notice = "Notice" (T text: Text = "text") {
        title: Text = "title",
        tone: Text = "tone",
        actions: Vec<Id> = "actions",
    }
    Timeline = "Timeline" (E entries: At<Vec<TimelineEntry>> = "entries") {
        title: Text = "title",
        on_post: Event = "onPost",
        on_settle: Event = "onSettle",
    }
    /// Who hears of what happens to the document, and whether the user does.
    Followers = "Followers" (F following: At<bool> = "following", N names: Text = "names") {
        on_toggle: Event = "onToggle",
    }
    Todos = "Todos" (E entries: At<Vec<TodoEntry>> = "entries") {
        on_new: Event = "onNew",
        on_close: Event = "onClose",
    }
    /// What a machine has written for the user, always marked as such.
    Drafts = "Drafts" (E entries: At<Vec<DraftEntry>> = "entries") {
        /// What leaves the house if the user asks.
        goes: Text = "goes",
        on_ask: Event = "onAsk",
        on_drop: Event = "onDrop",
    }
}

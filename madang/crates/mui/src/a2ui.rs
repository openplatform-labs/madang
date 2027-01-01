//! The messages that go to the browser, and a typed builder for everything in them. Nothing outside of this folder writes
//! component JSON.
//!
//! `docs/CATALOG.md` describes the components. Text of users belongs in the data model, so a component takes it as a
//! path (`At`); only the program's own words are written into a component directly.

mod value;
mod word;

mod event;
mod message;
mod pointer;
mod props;
mod shape;
mod ui;

mod basic;
mod form;
mod list;
mod page;

pub use basic::{Column, Divider, Row, TabItem, Tabs, TextLine};
pub use event::Event;
pub use form::{ActionBar, ActionButton, Dialog, InputField, LineItems, RecordPicker, Totals};
pub use list::{
    Board, Calendar, Chart, DataTable, FilterBar, Gantt, PeriodBar, StatTile, WorkQueue,
};
pub use message::{CATALOG, Message};
pub use page::{
    AppShell, Badge, Drafts, Field, FlowStrip, Followers, LoginCard, Notice, PageHeader,
    RelatedLine, Section, Split, StageTrack, Timeline, Todos,
};
pub use pointer::{assign, token};
pub use props::{Component, Props};
pub use shape::{
    BadgeValue, BoardCard, BoardColumn, CalendarData, CalendarItem, Cell, Change, ChartCategory,
    ChartData, ChartSeries, CommandHit, Crumb, DraftEntry, Facet, Fact, FlowDoc, FlowStep,
    GanttData, GanttRow, Line, LineCell, LineColumn, RailEntry, RailGroup, RailItem, RailLeaf,
    RecordHit, Ref, RelatedItem, SelectOption, ShellNotice, Stage, TableColumn, TableGroup,
    TableRow, TimelineEntry, TodoEntry, TotalRow, WorkAction, WorkItem,
};
pub use ui::{Id, Surface, Ui};
pub use value::{At, Flag, Named, Number, Text, Wire};
pub use word::{
    ActionName, Align, CellKind, ChartKind, CommandKind, DialogSize, EntryKind, FieldKind, Icon,
    InputKind, Justify, LineCellKind, LineKind, Mode, StageIcon, StepStatus, SurfaceId,
    TextVariant, Tone, TotalKind, Variant, Width,
};

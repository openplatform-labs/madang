//! Screens for the models of `mkernel`: modules describe them, and this crate talks to the browser. `GUIDE.md` shows how
//! to describe a screen and where the code for each part is.

pub mod a2ui;
pub mod act;
pub mod answers;
pub mod app;
pub mod ask;
pub mod blame;
pub mod button;
pub mod desk;
pub mod dialog;
pub mod dispatch;
pub mod drafts;
pub mod extras;
pub mod form;
pub mod format;
pub mod incoming;
pub mod list;
pub mod news;
pub mod password;
pub mod paths;
pub mod place;
pub mod reply;
pub mod report;
pub mod screen;
pub mod shell;
pub mod source;
pub mod spot;
pub mod testing;
pub mod todo;
pub mod typed;
pub mod views;

pub use a2ui::{ChartKind, DialogSize, Icon, InputKind, Mode, StageIcon, Tone};
pub use app::{App, Channels, Module, Rules, declare, declare_models, declare_screens, no_screens};
pub use views::{
    Amount, AskedRow, BoardView, Button, CalendarView, ChartView, Column, Command, DialogView,
    Elsewhere, Facet, FormView, GanttView, Item, LineField, Lines, ListView, Moves, Param,
    ParamKind, Queue, Related, Report, ReportCell, ReportChart, ReportColumn, ReportRow,
    ReportView, Screens, Section, Shortcut, Shortcuts, Stat, StatValue, Step, Totals, Views,
};

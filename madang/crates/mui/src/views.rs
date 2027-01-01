//! What a screen shows, as data. Modules build these in their `screens` function, and `Screens` checks them against the
//! models when the program starts. The fields are open to the code that shows the screens; modules use the methods.

mod asked_row;
pub mod check;
mod command;
mod dialog;
mod form;
mod home;
mod inside;
mod line;
mod list;
mod look;
mod param;
mod report;
mod screens;

pub use asked_row::AskedRow;
pub use command::Command;
pub use dialog::{DialogButton, DialogView, PrefillFn};
pub use form::{
    FactOf, FormView, FormWarning, Item, NextAction, Part, Related, Section, Step, Totals,
    TotalsRow, Track,
};
pub use home::{Amount, Queue, Stat, StatFn, StatSource, StatValue};
pub use line::{LineField, Lines, SectionLines};
pub use list::{
    BoardView, CalendarView, ChartView, Column, Condition, ConditionFn, Facet, GanttView, ListView,
    Moves, NEW,
};
pub use look::{Button, StageDef, StageGroup, ToneTable};
pub use param::{DefaultFn, Param, ParamKind};
pub use report::{
    Report, ReportCell, ReportChart, ReportColumn, ReportColumnKind, ReportFn, ReportRow,
    ReportView, Shortcut, Shortcuts,
};
pub use screens::{Elsewhere, Screens, Views};

pub(crate) use asked_row::{codes, is_single, is_whole, locks};

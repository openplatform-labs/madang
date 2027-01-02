//! What modules declare, and the checked result that the kernel runs on.

pub(crate) mod action;
pub(crate) mod automation;
pub(crate) mod builder;
pub(crate) mod extras;
pub(crate) mod field;
pub(crate) mod kind;
pub(crate) mod offer;
pub(crate) mod receiver;
pub(crate) mod registry;
pub(crate) mod rules;
pub mod script;
pub mod service;
pub(crate) mod spec;
pub(crate) mod tally;

pub use action::{Action, Outcome};
pub use builder::{Builder, ModelBuilder};
pub use field::{
    Field, boolean, choice, date, datetime, decimal, integer, many2many, many2one, money,
    multiline, one2many, related, text,
};
pub use kind::Kind;
pub use registry::{FieldDef, ModelDef, Registry};
pub use rules::{Access, Sequence};

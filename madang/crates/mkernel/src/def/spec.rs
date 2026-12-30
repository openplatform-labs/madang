//! Declarations as modules gave them, before they are checked and linked.

use super::action::Action;
use super::field::Field;
use super::script::Batch;
use crate::def::Outcome;
use crate::domain::Domain;
use crate::tx::Tx;
use crate::vals::Vals;
use crate::value::Value;
use mbase::Res;

/// Works on all these records of its model.
pub type BatchFn = fn(&mut Tx, &[i64]) -> Res<()>;
pub type RecordFn = fn(&mut Tx, i64) -> Res<()>;
pub type DefaultFn = fn(&mut Tx) -> Res<Value>;
pub type InverseFn = fn(&mut Tx, i64, &Value) -> Res<()>;
pub type ActionFn = fn(&mut Tx, &[i64], &Vals) -> Res<Outcome>;
pub type SeedFn = fn(&mut Tx) -> Res<()>;

#[derive(Debug, Clone, Default)]
pub(crate) struct ModelSpec {
    pub name: String,
    pub label: String,
    pub fields: Vec<(String, Field)>,
    pub computes: Vec<ComputeSpec>,
    pub order: Option<String>,
    pub title: Option<String>,
    pub search_by: Vec<String>,
    pub parent: Option<String>,
    pub uniques: Vec<UniqueSpec>,
    pub constraints: Vec<(Vec<String>, Batch)>,
    pub onchanges: Vec<(Vec<String>, RecordFn)>,
    pub on_create: Vec<Batch>,
    pub on_change: Vec<(Vec<String>, Batch)>,
    pub on_delete: Vec<BatchFn>,
    pub actions: Vec<Action>,
    pub before: Vec<(String, BatchFn)>,
    pub after: Vec<(String, BatchFn)>,
    pub logged: bool,
    pub history_groups: Vec<String>,
    pub private_names: bool,
    pub closed: bool,
    pub talks: Option<Talks>,
}

/// The groups that take part in what is said with people outside about a record.
#[derive(Debug, Clone)]
pub(crate) struct Talks {
    pub readers: Vec<String>,
    pub senders: Vec<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct ComputeSpec {
    pub fields: Vec<String>,
    pub run: Batch,
    pub deps: Vec<String>,
    pub reads: Vec<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct UniqueSpec {
    pub fields: Vec<String>,
    pub when: Domain,
    pub message: String,
}

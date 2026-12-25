//! All records in memory, with their indexes and a way to take changes back.

pub(crate) mod code;
mod index;
mod pairs;
mod row;
mod rows;
mod seen;
mod table;

use crate::def::registry::{FieldNo, ModelNo, Registry};
use crate::value::Value;
use mbase::{Error, Res};

pub(crate) use row::Row;
pub(crate) use rows::Rows;
pub(crate) use seen::Seen;
pub(crate) use table::Table;

pub(crate) struct Store {
    /// By `ModelNo`.
    pub tables: Vec<Table>,
    /// How many transactions have changed something. `write_seq` of a record is the one that wrote it last.
    pub commits: i64,
}

/// How to take one change back.
pub(crate) enum Undo {
    Insert {
        model: ModelNo,
        id: i64,
        next_id: i64,
    },
    Remove {
        model: ModelNo,
        id: i64,
        row: Row,
    },
    Set {
        field: FieldNo,
        id: i64,
        old: Value,
    },
}

impl Store {
    pub fn new(reg: &Registry) -> Res<Store> {
        let mut tables = Vec::new();
        for model in &reg.models {
            tables.push(Table::new(reg, model)?);
        }
        Ok(Store { tables, commits: 0 })
    }

    pub fn table(&self, model: ModelNo) -> Res<&Table> {
        self.tables.get(model.0).ok_or_else(|| no_table(model))
    }

    pub fn table_mut(&mut self, model: ModelNo) -> Res<&mut Table> {
        self.tables.get_mut(model.0).ok_or_else(|| no_table(model))
    }

    pub fn undo(&mut self, reg: &Registry, change: Undo) -> Res<()> {
        match change {
            Undo::Insert { model, id, next_id } => {
                let table = self.table_mut(model)?;
                table.remove(id)?;
                table.next_id = next_id;
            }
            Undo::Remove { model, id, row } => self.table_mut(model)?.insert(id, row)?,
            Undo::Set { field, id, old } => {
                let def = reg.def(field)?;
                let slot = def.slot.ok_or_else(|| no_slot(def.name.as_str()))?;
                self.table_mut(def.model)?.set(id, slot, &old)?;
            }
        }
        Ok(())
    }
}

fn no_table(model: ModelNo) -> Error {
    Error::Bug(format!("there is no table {}", model.0))
}

pub(crate) fn no_slot(field: &str) -> Error {
    Error::Bug(format!("{field} is not stored"))
}

//! Records that a module brings along.

use super::Tx;
use crate::def::registry::ModelDef;
use crate::def::spec::SeedFn;
use crate::domain::field;
use crate::store::{Seen, no_slot};
use crate::vals;
use crate::vals::Vals;
use crate::value::Value;
use mbase::{Error, Res};

impl Tx<'_> {
    /// Makes the record at the first start and gives the same one from then on, however users have changed it. It can't
    /// be deleted, so code may count on it. `key` is like `base.krw`, with the name of the module first.
    pub fn seed(&mut self, key: &str, model: &str, vals: Vals) -> Res<i64> {
        if let Some(id) = self.seeded(key)? {
            return Ok(id);
        }
        self.op(|tx| {
            tx.sudo(|tx| {
                let id = tx.create(model, vals)?;
                tx.create(
                    "ir.xid",
                    vals! { "name" => key, "model" => model, "res_id" => id },
                )?;
                Ok(id)
            })
        })
    }

    /// Runs `work` at the first start only, for records that users may delete.
    pub fn seed_once(&mut self, key: &str, work: SeedFn) -> Res<()> {
        if self.seeded(key)?.is_some() {
            return Ok(());
        }
        self.op(|tx| {
            tx.sudo(|tx| {
                work(tx)?;
                tx.create("ir.xid", vals! { "name" => key })?;
                Ok(())
            })
        })
    }

    /// The record that `seed` made for this key.
    pub fn xid(&self, key: &str) -> Res<i64> {
        self.seeded(key)?
            .ok_or_else(|| Error::Bug(format!("nothing was seeded as {key}")))
    }

    /// The names never change, so computations may look them up without declaring it.
    fn seeded(&self, key: &str) -> Res<Option<i64>> {
        let name = self.reg.field("ir.xid", "name")?;
        let record = self.reg.field("ir.xid", "res_id")?;
        let table = self.store.table(name.model)?;
        let slots = name.slot.zip(record.slot);
        let (name, record) = slots.ok_or_else(|| no_slot("ir.xid"))?;
        let key = Value::from(key);
        let found = table.having(name, &key, usize::MAX).unwrap_or_default();
        let is_it = |id: &&i64| table.value(**id, name) == Some(Seen::of(&key));
        let Some(found) = found.iter().find(is_it) else {
            return Ok(None);
        };
        Ok(match table.value(*found, record) {
            Some(Seen::Int(id)) => Some(id),
            _ => None,
        })
    }

    pub(super) fn is_seeded(&mut self, model: &ModelDef, id: i64) -> Res<bool> {
        let known = field("res_id")
            .eq(id)
            .and(field("model").eq(model.name.as_str()));
        self.sudo(|tx| Ok(tx.find("ir.xid", known)?.is_some()))
    }
}

use super::index::{Index, NOTHING, hash};
use super::no_slot;
use super::pairs::{Pair, Pairs};
use super::row::Row;
use super::rows::{Rows, number_of};
use super::seen::Seen;
use crate::crew::share_out;
use crate::def::kind::Kind;
use crate::def::registry::{ModelDef, Registry};
use crate::value::Value;
use mbase::Res;

pub(crate) struct Table {
    pub rows: Rows,
    pub next_id: i64,
    /// By slot.
    indexes: Vec<Option<Index>>,
    uniques: Vec<Unique>,
}

struct Unique {
    slots: Vec<usize>,
    /// By what the values in these slots count as.
    pairs: Pairs,
}

impl Table {
    pub fn new(reg: &Registry, model: &ModelDef) -> Res<Table> {
        let mut indexes = Vec::new();
        for field in &model.slots {
            let def = reg.def(*field)?;
            // Most searches are for documents in a certain state.
            let is_choice = matches!(def.kind, Kind::Choice(_));
            indexes.push((is_choice || def.indexed).then(|| Index::new(&def.kind)));
        }
        let mut uniques = Vec::new();
        for unique in &model.uniques {
            let mut slots = Vec::new();
            for field in &unique.fields {
                let def = reg.def(*field)?;
                slots.push(def.slot.ok_or_else(|| no_slot(def.name.as_str()))?);
            }
            uniques.push(Unique {
                slots,
                pairs: Pairs::default(),
            });
        }
        Ok(Table {
            rows: Rows::default(),
            next_id: 1,
            indexes,
            uniques,
        })
    }

    pub fn value(&self, id: i64, slot: usize) -> Option<Seen<'_>> {
        self.rows.get(id)?.get(slot)
    }

    /// The rows of these records. One that doesn't exist is left out.
    pub fn rows_of(&self, ids: &[i64]) -> Vec<(i64, &Row)> {
        let mut found = Vec::new();
        for id in ids {
            found.extend(self.rows.get(*id).map(|row| (*id, row)));
        }
        found
    }

    /// The id has to be free.
    pub fn insert(&mut self, id: i64, row: Row) -> Res<()> {
        let number = number_of(id)?;
        for (index, value) in self.indexes.iter_mut().zip(row.cells()) {
            if let Some(index) = index {
                index.add(number, value);
            }
        }
        for unique in &mut self.uniques {
            unique.pairs.insert(unique.pair(number, &row));
        }
        self.rows.insert(id, row)
    }

    pub fn remove(&mut self, id: i64) -> Res<Option<Row>> {
        let Some(row) = self.rows.remove(id) else {
            return Ok(None);
        };
        let number = number_of(id)?;
        for (index, value) in self.indexes.iter_mut().zip(row.cells()) {
            if let Some(index) = index {
                index.cut(number, value);
            }
        }
        for unique in &mut self.uniques {
            unique.pairs.remove(unique.pair(number, &row));
        }
        Ok(Some(row))
    }

    /// Gives the value that was there, or `None` if the record or the slot doesn't exist.
    pub fn set(&mut self, id: i64, slot: usize, value: &Value) -> Res<Option<Value>> {
        let new = match self.rows.get(id) {
            Some(row) => row.with(slot, value)?,
            None => None,
        };
        let Some(new) = new else {
            return Ok(None);
        };
        let number = number_of(id)?;
        let mut old = Value::Null;
        if let Some(row) = self.rows.get(id) {
            let before = row.get(slot).unwrap_or(Seen::Null);
            if let Some(Some(index)) = self.indexes.get_mut(slot) {
                index.cut(number, before);
                index.add(number, Seen::of(value));
            }
            for unique in &mut self.uniques {
                if unique.slots.contains(&slot) {
                    unique.pairs.remove(unique.pair(number, row));
                    unique.pairs.insert(unique.pair(number, &new));
                }
            }
            old = before.value();
        }
        self.rows.insert(id, new)?;
        Ok(Some(old))
    }

    /// Makes all indexes anew. For many records this is much quicker than to add each of them.
    pub fn index_all(&mut self) -> Res<()> {
        let mut found: Vec<Vec<Pair>> = self.indexes.iter().map(|_| Vec::new()).collect();
        let mut keys: Vec<Vec<Pair>> = self.uniques.iter().map(|_| Vec::new()).collect();
        for (id, row) in self.rows.iter() {
            let number = u32::try_from(id).unwrap_or(0);
            let columns = self.indexes.iter().zip(&mut found);
            for ((index, pairs), value) in columns.zip(row.cells()) {
                if let Some(index) = index {
                    index.pairs_of(number, value, pairs);
                }
            }
            for (unique, pairs) in self.uniques.iter().zip(&mut keys) {
                pairs.push(unique.pair(number, row));
            }
        }
        found.append(&mut keys);
        let count: usize = found.iter().map(|pairs| pairs.len()).sum();
        let mut columns = share_out(found, count.saturating_mul(8), Pairs::of)?;
        let keys = columns.split_off(self.indexes.len().min(columns.len()));
        for (index, pairs) in self.indexes.iter_mut().zip(columns) {
            if let Some(index) = index {
                index.pairs = pairs;
            }
        }
        for (unique, pairs) in self.uniques.iter_mut().zip(keys) {
            unique.pairs = pairs;
        }
        Ok(())
    }

    fn index(&self, slot: usize) -> Option<&Index> {
        self.indexes.get(slot)?.as_ref()
    }

    /// The records whose relation in this slot points to `target`, in the order of their ids.
    pub fn owners(&self, slot: usize, target: i64) -> Vec<i64> {
        self.having(slot, &Value::Ref(target), usize::MAX)
            .unwrap_or_default()
    }

    /// Up to `most` records with this value in an indexed slot, or with a link to it, in the order of their ids. There may
    /// be some with a value that only looks alike, which doesn't happen with links and choices. `None` if the slot has no
    /// index for such a value.
    pub fn having(&self, slot: usize, value: &Value, most: usize) -> Option<Vec<i64>> {
        let index = self.index(slot)?;
        let number = index.number(Seen::of(value))?;
        let alike = index.pairs.since(number);
        let alike = alike.take_while(|pair| pair.number() == number);
        Some(alike.map(|pair| pair.id()).take(most).collect())
    }

    /// Up to `most` records whose value in this slot is neither empty, nor less than `from`, nor more than `to`. There may
    /// be some a bit outside. `None` if the slot has no index with an order.
    pub fn between(
        &self,
        slot: usize,
        from: &Value,
        to: Option<&Value>,
        most: usize,
    ) -> Option<Vec<i64>> {
        let index = self.index(slot).filter(|index| index.has_order())?;
        let first = index.number(Seen::of(from))?.max(NOTHING.saturating_add(1));
        let last = match to {
            Some(to) => index.number(Seen::of(to))?,
            None => u32::MAX,
        };
        let all = index.pairs.since(first);
        let inside = all.take_while(|pair| pair.number() <= last);
        Some(inside.map(|pair| pair.id()).take(most).collect())
    }

    /// The records with the same values in the fields of this unique key, the record itself included.
    pub fn twins(&self, unique: usize, id: i64) -> Vec<i64> {
        let Some((unique, row)) = self.uniques.get(unique).zip(self.rows.get(id)) else {
            return Vec::new();
        };
        let number = unique.number(row);
        let alike = unique.pairs.since(number);
        alike
            .take_while(|pair| pair.number() == number)
            .map(|pair| pair.id())
            .filter(|other| {
                let other = self.rows.get(*other);
                other.is_some_and(|other| unique.parts(other) == unique.parts(row))
            })
            .collect()
    }

    /// Whether the indexes are what they would be if they were made anew from the rows.
    pub fn is_sound(&self, reg: &Registry, model: &ModelDef) -> Res<bool> {
        let mut table = Table::new(reg, model)?;
        table.rows = self.rows.clone();
        table.index_all()?;
        let mut pairs = self.indexes.iter().zip(&table.indexes);
        let mut uniques = self.uniques.iter().zip(&table.uniques);
        Ok(pairs.all(|pair| match pair {
            (Some(one), Some(other)) => one.pairs.is_like(&other.pairs),
            (one, other) => one.is_none() && other.is_none(),
        }) && uniques.all(|(one, other)| one.pairs.is_like(&other.pairs)))
    }
}

impl Unique {
    /// The bytes of the values, which are the same only for the same values.
    fn parts<'r>(&self, row: &'r Row) -> Vec<&'r [u8]> {
        self.slots
            .iter()
            .map(|slot| row.part(*slot).unwrap_or_default())
            .collect()
    }

    fn number(&self, row: &Row) -> u32 {
        hash(self.parts(row).into_iter())
    }

    fn pair(&self, id: u32, row: &Row) -> Pair {
        Pair::new(self.number(row), id)
    }
}

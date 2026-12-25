//! Puts records in order.

use super::Tx;
use crate::def::kind::Kind;
use crate::def::registry::{FieldDef, ModelNo, SortKey, Step};
use crate::store::Seen;
use crate::value::Value;
use mbase::Res;
use std::cmp::Ordering;
use std::ops::Range;

impl Tx<'_> {
    /// All of the records in the order of their model. `ids` have to be in ascending order here and below.
    pub(super) fn in_order(&mut self, model: ModelNo, ids: &[i64]) -> Res<Vec<i64>> {
        let keys = &self.reg.model_def(model)?.order;
        self.sort(model, keys, ids, 0..ids.len())
    }

    /// The records that come to stand in this part of the order.
    pub(super) fn sort(
        &mut self,
        model: ModelNo,
        keys: &[SortKey],
        ids: &[i64],
        part: Range<usize>,
    ) -> Res<Vec<i64>> {
        let end = part.end.min(ids.len());
        let start = part.start.min(end);
        let count = end.saturating_sub(start);
        let id = self.reg.way(model, "id")?.steps;
        if let Some(key) = keys.first().filter(|key| key.path == id) {
            return Ok(if key.descending {
                ids.iter().rev().skip(start).take(count).copied().collect()
            } else {
                ids.iter().skip(start).take(count).copied().collect()
            });
        }
        if count == 0 || ids.len() < 2 {
            return Ok(ids.iter().skip(start).take(count).copied().collect());
        }
        let mut steps: Vec<Step> = Vec::new();
        for key in keys {
            steps.extend(key.path.iter().copied());
        }
        // A computation doesn't depend on the order, so it takes the values as they are.
        if !self.frames.is_empty() {
            steps.clear();
        }
        self.make_ready(&steps)?;
        let mut computed = Vec::new();
        for key in keys {
            computed.push(self.computed(&key.path, ids, |tx, id| tx.sort_value(key, id))?);
        }
        let guards = self.make_ready(&steps)?;
        let sight = self.sight(&guards, ids.len());
        let mut routes = Vec::new();
        for (key, computed) in keys.iter().zip(&computed) {
            routes.push(sight.route(&key.path, computed.as_deref(), true)?);
        }

        let rows = self.store.table(model)?.rows_of(ids);
        let mut values: Vec<Seen> = Vec::new();
        let mut order: Vec<(i64, usize)> = Vec::new();
        for (place, (_, row)) in rows.iter().enumerate() {
            let own = values.len();
            for route in &mut routes {
                values.push(route.read(place, row).unwrap_or(Seen::Null));
            }
            let first = values.get(own).zip(keys.first());
            let first = first.map_or(0, |(value, key)| rank(*value, key.descending));
            order.push((first, place));
        }
        let width = keys.len();
        let by_values = |a: &(i64, usize), b: &(i64, usize)| {
            let values_of = |place: usize| {
                let from = place.saturating_mul(width);
                let values = values.get(from..from.saturating_add(width));
                values.unwrap_or_default().iter().copied()
            };
            a.0.cmp(&b.0)
                .then_with(|| compare(keys, values_of(a.1), values_of(b.1)))
                .then(a.1.cmp(&b.1))
        };
        // Only the part itself has to be sorted. The rest just has to be on its right side.
        if end < order.len() {
            order.select_nth_unstable_by(end, |a, b| by_values(a, b));
            order.truncate(end);
        }
        if start > 0 && start < order.len() {
            order.select_nth_unstable_by(start, |a, b| by_values(a, b));
        }
        let mut part = order.split_off(start.min(order.len()));
        part.sort_unstable_by(|a, b| by_values(a, b));
        let id_at = |(_, place): &(i64, usize)| rows.get(*place).map(|(id, _)| *id);
        Ok(part.iter().filter_map(id_at).collect())
    }

    /// A choice sorts by the place of its option.
    pub(super) fn sort_value(&mut self, key: &SortKey, id: i64) -> Res<Value> {
        let Some((last, inner)) = key.path.split_last() else {
            return Ok(Value::Null);
        };
        let mut here = id;
        for step in inner {
            match self.sort_ready(self.reg.def(step.field)?, here)? {
                Value::Ref(next) if self.may_pass(step, next)? => here = next,
                _ => return Ok(Value::Null),
            }
        }
        let last = self.reg.def(last.field)?;
        let value = self.sort_ready(last, here)?;
        match (&last.kind, value) {
            (Kind::Choice(options), Value::Text(key)) => {
                let place = options.iter().position(|(known, _)| *known == key);
                Ok(place.map_or(Value::Null, Value::from))
            }
            (_, value) => Ok(value),
        }
    }

    fn sort_ready(&mut self, def: &FieldDef, id: i64) -> Res<Value> {
        if !def.stored {
            self.ensure(def, &[id])?;
        }
        Ok(self.ready(def, id)?.value())
    }
}

/// An empty value comes last, or first in a descending order.
pub(super) fn compare<'v, A, B>(keys: &[SortKey], a: A, b: B) -> Ordering
where
    A: Iterator<Item = Seen<'v>>,
    B: Iterator<Item = Seen<'v>>,
{
    for ((a, b), key) in a.zip(b).zip(keys.iter()) {
        let order = match (a, b) {
            (Seen::Null, Seen::Null) => Ordering::Equal,
            (Seen::Null, _) => Ordering::Greater,
            (_, Seen::Null) => Ordering::Less,
            (a, b) => a.cmp(&b),
        };
        let order = if key.descending {
            order.reverse()
        } else {
            order
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    Ordering::Equal
}

/// A number that tells most values apart without looking them up: a lower one means that the value comes first, and
/// equal ones mean nothing.
fn rank(value: Seen, descending: bool) -> i64 {
    let rank = match value {
        Seen::Null => i64::MAX,
        Seen::Bool(value) => i64::from(value),
        Seen::Int(value) | Seen::Ref(value) => value,
        // Amounts have up to 70 bits.
        Seen::Dec(value) => {
            let shorter = value.raw() >> 7;
            i64::try_from(shorter).unwrap_or(if shorter < 0 { i64::MIN } else { i64::MAX })
        }
        Seen::Text(text) => {
            let mut start = [0_u8; 8];
            for (place, byte) in start.iter_mut().zip(text) {
                *place = *byte;
            }
            i64::try_from(u64::from_be_bytes(start) >> 1).unwrap_or(i64::MAX)
        }
        Seen::Date(date) => i64::from(date.days()),
        Seen::DateTime(at) => at.secs(),
        Seen::Refs(_) => 0,
    };
    if descending { !rank } else { rank }
}

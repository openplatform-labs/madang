//! Reads the values at the end of a path, for one record after the other.

use super::Tx;
use super::scan::{Door, Sight, keep};
use crate::def::kind::Kind;
use crate::def::registry::Step;
use crate::store::{Row, Seen};
use crate::value::Value;
use mbase::{Error, Res};

pub(super) enum Route<'s> {
    Here(usize),
    /// A choice counts by the place of its option.
    Choice {
        slot: usize,
        options: &'s [(String, String)],
    },
    Behind(Box<Leg<'s>>),
    /// These were computed before, one for each record.
    Given(&'s [Value]),
}

pub(super) struct Leg<'s> {
    slot: usize,
    door: Door<'s>,
    rest: Route<'s>,
    /// By id. The inner `None` is for a record without a value.
    known: Vec<Option<Option<Seen<'s>>>>,
}

impl Tx<'_> {
    /// The value for each of these records if it isn't simply in the store.
    pub(super) fn computed<F: Fn(&mut Self, i64) -> Res<Value>>(
        &mut self,
        path: &[Step],
        ids: &[i64],
        value_of: F,
    ) -> Res<Option<Vec<Value>>> {
        let guards = self.guards(path)?;
        if self
            .sight(&guards, ids.len())
            .stored(path, false)?
            .is_some()
        {
            return Ok(None);
        }
        // One computation for all is quicker than one for each.
        if let [only] = path {
            self.ensure(self.reg.def(only.field)?, ids)?;
        }
        let mut values = Vec::new();
        for id in ids {
            values.push(value_of(self, *id)?);
        }
        Ok(Some(values))
    }
}

impl<'s> Sight<'s> {
    /// To the values as they are, or `by_place` to what they are sorted by. `computed` is what `Tx::computed` has found.
    pub fn route(
        &self,
        path: &[Step],
        computed: Option<&'s [Value]>,
        by_place: bool,
    ) -> Res<Route<'s>> {
        if let Some(values) = computed {
            return Ok(Route::Given(values));
        }
        let lost = || Error::Bug("a value is neither stored nor computed".to_string());
        self.stored(path, by_place)?.ok_or_else(lost)
    }

    /// `None` if a value on the way, or one that a rule there looks at, isn't stored.
    fn stored(&self, path: &[Step], by_place: bool) -> Res<Option<Route<'s>>> {
        let Some((last, inner)) = path.split_last() else {
            return Ok(None);
        };
        let last = self.reg.def(last.field)?;
        let Some(slot) = last.slot else {
            return Ok(None);
        };
        let mut route = match &last.kind {
            Kind::Choice(options) if by_place => Route::Choice {
                slot,
                options: options.as_slice(),
            },
            _ => Route::Here(slot),
        };
        for step in inner.iter().rev() {
            let (Some(slot), Some(door)) = (self.reg.def(step.field)?.slot, self.door(step)?)
            else {
                return Ok(None);
            };
            route = Route::Behind(Box::new(Leg {
                slot,
                door,
                rest: route,
                known: Vec::new(),
            }));
        }
        Ok(Some(route))
    }
}

impl<'s> Route<'s> {
    /// `None` if the path ends before, or in a record that the user may not read. `place` is that of the record in the
    /// whole list.
    pub fn read(&mut self, place: usize, row: &'s Row) -> Option<Seen<'s>> {
        match self {
            Route::Here(slot) => row.get(*slot),
            Route::Choice { slot, options } => {
                let Seen::Text(key) = row.get(*slot)? else {
                    return None;
                };
                let place = options
                    .iter()
                    .position(|(known, _)| known.as_bytes() == key)?;
                i64::try_from(place).ok().map(Seen::Int)
            }
            Route::Behind(leg) => leg.read(place, row),
            Route::Given(values) => values.get(place).map(Seen::of),
        }
    }
}

impl<'s> Leg<'s> {
    fn read(&mut self, place: usize, row: &'s Row) -> Option<Seen<'s>> {
        let Seen::Ref(id) = row.get(self.slot)? else {
            return None;
        };
        let index = usize::try_from(id).unwrap_or(0);
        if let Some(Some(value)) = self.known.get(index) {
            return *value;
        }
        let row = self.door.open(id);
        let value = row.and_then(|row| self.rest.read(place, row));
        if self.door.is_long {
            keep(&mut self.known, index, value);
        }
        value
    }
}

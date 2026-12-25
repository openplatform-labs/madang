//! Looks through many records at once. What is the same for all of them is looked up before, and what was found out about
//! a record that others lead to is kept for the next one.

use super::Tx;
use super::plan::{Plan, Test};
use crate::def::registry::{FieldNo, ModelNo, Registry, Step};
use crate::def::rules::Access;
use crate::store::{Row, Seen, Store, Table};
use mbase::{Error, Res};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Which records guarded steps may pass, by their model. The system passes all.
pub(super) enum Guards {
    None,
    Plans(BTreeMap<ModelNo, Arc<Plan>>),
}

impl Tx<'_> {
    /// Computes all that is due on these steps and in the rules that guard them, so that the store alone can answer.
    pub(super) fn make_ready(&mut self, steps: &[Step]) -> Res<Guards> {
        for _ in 0..super::compute::MAX_ROUNDS {
            let guards = self.guards(steps)?;
            let mut fields: BTreeSet<FieldNo> = steps.iter().map(|step| step.field).collect();
            if let Guards::Plans(plans) = &guards {
                for plan in plans.values() {
                    fields.extend(plan.steps().iter().map(|step| step.field));
                }
            }
            let mut due = Vec::new();
            for field in fields {
                // What a one2many shows depends on the links of its lines.
                let link = self.reg.def(field)?.inverse.unwrap_or(field);
                if self.work.todo.contains_key(&link) {
                    due.push(link);
                }
            }
            if due.is_empty() {
                return Ok(guards);
            }
            for field in due {
                self.ensure_due(self.reg.def(field)?)?;
            }
        }
        Err(Error::Bug("a search does not settle".to_string()))
    }

    pub(super) fn guards(&mut self, steps: &[Step]) -> Res<Guards> {
        if self.sudo {
            return Ok(Guards::None);
        }
        let mut plans = BTreeMap::new();
        for step in steps.iter().filter(|step| step.guarded) {
            let target = self.reg.target_of(self.reg.def(step.field)?)?;
            plans.insert(target, self.access_plan(target, Access::Read)?);
        }
        Ok(Guards::Plans(plans))
    }

    /// For the time in which nothing changes.
    pub(super) fn sight<'s>(&'s self, guards: &'s Guards, count: usize) -> Sight<'s> {
        Sight {
            reg: self.reg,
            store: &*self.store,
            guards,
            is_long: count > FEW,
        }
    }
}

/// Up to so many records, keeping what was found out costs more than it saves.
const FEW: usize = 100;

pub(super) struct Sight<'s> {
    pub reg: &'s Registry,
    store: &'s Store,
    guards: &'s Guards,
    is_long: bool,
}

impl<'s> Sight<'s> {
    /// `None` if the plan looks at a value that isn't stored.
    pub fn quick(&self, plan: &'s Plan) -> Res<Option<Quick<'s>>> {
        Ok(match plan {
            Plan::Always(value) => Some(Quick::Always(*value)),
            Plan::Not(inner) => self.quick(inner)?.map(|inner| Quick::Not(Box::new(inner))),
            Plan::Every(parts) => self.quick_parts(parts)?.map(Quick::Every),
            Plan::Either(parts) => self.quick_parts(parts)?.map(Quick::Either),
            Plan::Test { path, test } => {
                let Some((last, inner)) = path.split_last() else {
                    return Ok(Some(Quick::Always(false)));
                };
                let last = self.reg.def(last.field)?;
                let Some(slot) = last.slot else {
                    return Ok(None);
                };
                let without = test.holds(Seen::of(&last.kind.empty()));
                self.behind(inner, Quick::Test { slot, test }, without)?
            }
            Plan::Exists { path, inside } => match self.quick(inside)? {
                Some(inside) => self.behind(path, inside, false)?,
                None => None,
            },
        })
    }

    fn quick_parts(&self, parts: &'s [Plan]) -> Res<Option<Vec<Quick<'s>>>> {
        let mut all = Vec::new();
        for part in parts {
            match self.quick(part)? {
                Some(part) => all.push(part),
                None => return Ok(None),
            }
        }
        Ok(Some(all))
    }

    /// `inside` is about the record that the path leads to, and `without` is the result if there is none.
    fn behind(&self, path: &[Step], inside: Quick<'s>, without: bool) -> Res<Option<Quick<'s>>> {
        let mut quick = inside;
        for step in path.iter().rev() {
            let def = self.reg.def(step.field)?;
            let links = match (def.inverse, def.slot) {
                (Some(inverse), _) => {
                    let back = self.reg.def(inverse)?;
                    let Some(slot) = back.slot else {
                        return Ok(None);
                    };
                    Links::To(self.store.table(back.model)?, slot)
                }
                (None, Some(slot)) => Links::In(slot),
                (None, None) => return Ok(None),
            };
            let Some(door) = self.door(step)? else {
                return Ok(None);
            };
            quick = Quick::Behind(Box::new(Behind {
                links,
                door,
                inside: quick,
                without,
                known: Vec::new(),
            }));
        }
        Ok(Some(quick))
    }

    /// `None` if a rule looks at a value that isn't stored.
    pub fn door(&self, step: &Step) -> Res<Option<Door<'s>>> {
        let model = self.reg.target_of(self.reg.def(step.field)?)?;
        let rule = match self.guards {
            Guards::Plans(plans) if step.guarded => {
                let lost = || Error::Bug("a search lost the rules of a step".to_string());
                let plan: &'s Plan = plans.get(&model).ok_or_else(lost)?;
                match self.quick(plan)? {
                    Some(rule) => rule,
                    None => return Ok(None),
                }
            }
            _ => Quick::Always(true),
        };
        Ok(Some(Door {
            table: self.store.table(model)?,
            rule,
            is_long: self.is_long,
        }))
    }
}

/// The way into the records that a step leads to, for who may read them.
pub(super) struct Door<'s> {
    table: &'s Table,
    rule: Quick<'s>,
    /// Whether it is worth to keep what is found out about a record.
    pub is_long: bool,
}

impl<'s> Door<'s> {
    pub fn open(&mut self, id: i64) -> Option<&'s Row> {
        let row = self.table.rows.get(id)?;
        self.rule.holds(id, row).then_some(row)
    }
}

/// A plan with all names, rules and tables looked up. It gives the same answers as `Tx::meets`.
pub(super) enum Quick<'s> {
    Always(bool),
    Not(Box<Quick<'s>>),
    Every(Vec<Quick<'s>>),
    Either(Vec<Quick<'s>>),
    Test { slot: usize, test: &'s Test },
    Behind(Box<Behind<'s>>),
}

/// Something about one of the records that a relation leads to.
pub(super) struct Behind<'s> {
    links: Links<'s>,
    door: Door<'s>,
    inside: Quick<'s>,
    without: bool,
    /// By id.
    known: Vec<Option<bool>>,
}

enum Links<'s> {
    /// The ids are in the record itself.
    In(usize),
    /// The lines in this table point to the record.
    To(&'s Table, usize),
}

impl Quick<'_> {
    pub fn holds(&mut self, id: i64, row: &Row) -> bool {
        match self {
            Quick::Always(value) => *value,
            Quick::Not(inner) => !inner.holds(id, row),
            Quick::Every(parts) => parts.iter_mut().all(|part| part.holds(id, row)),
            Quick::Either(parts) => parts.iter_mut().any(|part| part.holds(id, row)),
            Quick::Test { slot, test } => row.get(*slot).is_some_and(|value| test.holds(value)),
            Quick::Behind(behind) => behind.holds(id, row),
        }
    }
}

impl Behind<'_> {
    fn holds(&mut self, id: i64, row: &Row) -> bool {
        match self.links {
            Links::In(slot) => {
                let ids = row.get(slot).map_or(Vec::new(), |value| value.ids());
                if ids.is_empty() {
                    return self.without;
                }
                ids.iter().any(|id| self.passes(*id))
            }
            Links::To(table, slot) => table.owners(slot, id).iter().any(|id| self.look_at(*id)),
        }
    }

    fn passes(&mut self, id: i64) -> bool {
        if !self.door.is_long {
            return self.look_at(id);
        }
        let place = usize::try_from(id).unwrap_or(0);
        if let Some(Some(passes)) = self.known.get(place) {
            return *passes;
        }
        let passes = self.look_at(id);
        keep(&mut self.known, place, passes);
        passes
    }

    fn look_at(&mut self, id: i64) -> bool {
        match self.door.open(id) {
            Some(row) => self.inside.holds(id, row),
            None => self.without,
        }
    }
}

/// Ids are given in turn, so there are hardly more places than records.
pub(super) fn keep<T: Clone>(known: &mut Vec<Option<T>>, place: usize, found: T) {
    if known.len() <= place {
        known.resize(place.saturating_add(1), None);
    }
    if let Some(known) = known.get_mut(place) {
        *known = Some(found);
    }
}

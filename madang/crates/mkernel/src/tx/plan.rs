//! A condition with its names looked up and its right sides known, and how it is tested on a record.

use super::Tx;
use crate::def::kind::Kind;
use crate::def::registry::{Back, FieldDef, Step};
use crate::store::Seen;
use crate::value::Value;
use mbase::Res;
use mbase::text::Needle;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Plan {
    Always(bool),
    Not(Box<Plan>),
    Every(Vec<Plan>),
    Either(Vec<Plan>),
    /// The value at the end of a path of many2one.
    Test {
        path: Vec<Step>,
        test: Test,
    },
    /// The last step is a relation of any kind, and one of its records passes.
    Exists {
        path: Vec<Step>,
        inside: Box<Plan>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Test {
    /// One of these, in ascending order.
    In(Vec<Value>),
    Less(Value),
    LessOrEqual(Value),
    Greater(Value),
    GreaterOrEqual(Value),
    Contains(Needle),
    StartsWith(String),
}

impl Test {
    /// Nothing is above or below an empty value, and an empty text contains nothing.
    pub fn holds(&self, value: Seen) -> bool {
        let compares = |limit: &Value| value != Seen::Null && *limit != Value::Null;
        match self {
            Test::In(values) => values
                .binary_search_by(|known| Seen::of(known).cmp(&value))
                .is_ok(),
            Test::Less(limit) => compares(limit) && value < Seen::of(limit),
            Test::LessOrEqual(limit) => compares(limit) && value <= Seen::of(limit),
            Test::Greater(limit) => compares(limit) && value > Seen::of(limit),
            Test::GreaterOrEqual(limit) => compares(limit) && value >= Seen::of(limit),
            Test::Contains(needle) => match value {
                Seen::Text(_) => needle.is_in(value.text()),
                _ => needle.is_empty(),
            },
            Test::StartsWith(start) => match value {
                Seen::Text(text) => text.starts_with(start.as_bytes()),
                _ => start.is_empty(),
            },
        }
    }
}

impl Plan {
    /// Settles the parts whose result is known without a record.
    pub fn every(parts: Vec<Plan>) -> Plan {
        let mut open = Vec::new();
        for part in parts {
            match part {
                Plan::Always(true) => {}
                Plan::Always(false) => return Plan::Always(false),
                Plan::Every(inner) => open.extend(inner),
                other => open.push(other),
            }
        }
        match open.len() {
            0 => Plan::Always(true),
            1 => open.pop().unwrap_or(Plan::Always(true)),
            _ => Plan::Every(open),
        }
    }

    pub fn either(parts: Vec<Plan>) -> Plan {
        let mut open = Vec::new();
        for part in parts {
            match part {
                Plan::Always(false) => {}
                Plan::Always(true) => return Plan::Always(true),
                Plan::Either(inner) => open.extend(inner),
                other => open.push(other),
            }
        }
        match open.len() {
            0 => Plan::Always(false),
            1 => open.pop().unwrap_or(Plan::Always(false)),
            _ => Plan::Either(open),
        }
    }

    pub fn negate(self) -> Plan {
        match self {
            Plan::Always(value) => Plan::Always(!value),
            Plan::Not(inner) => *inner,
            other => Plan::Not(Box::new(other)),
        }
    }

    /// All that it goes along, here and in the records that others lead to.
    pub fn steps(&self) -> Vec<Step> {
        let mut found = Vec::new();
        self.add_steps(&mut found);
        found
    }

    fn add_steps(&self, found: &mut Vec<Step>) {
        match self {
            Plan::Always(_) => {}
            Plan::Not(inner) => inner.add_steps(found),
            Plan::Every(parts) | Plan::Either(parts) => {
                for part in parts {
                    part.add_steps(found);
                }
            }
            Plan::Test { path, .. } => found.extend(path.iter().copied()),
            Plan::Exists { path, inside } => {
                found.extend(path.iter().copied());
                inside.add_steps(found);
            }
        }
    }
}

impl Tx<'_> {
    pub(super) fn meets(&mut self, plan: &Plan, id: i64) -> Res<bool> {
        match plan {
            Plan::Always(value) => Ok(*value),
            Plan::Not(inner) => Ok(!self.meets(inner, id)?),
            Plan::Every(parts) => {
                for part in parts {
                    if !self.meets(part, id)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            Plan::Either(parts) => {
                for part in parts {
                    if self.meets(part, id)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            Plan::Test { path, test } => {
                let Some((last, inner)) = path.split_last() else {
                    return Ok(false);
                };
                let last = self.reg.def(last.field)?;
                let Some(holder) = self.follow_seen(inner, id)? else {
                    return Ok(test.holds(Seen::of(&last.kind.empty())));
                };
                self.ensure(last, &[holder])?;
                Ok(test.holds(self.ready(last, holder)?))
            }
            Plan::Exists { path, inside } => {
                let Some((last, inner)) = path.split_last() else {
                    return Ok(false);
                };
                let def = self.reg.def(last.field)?;
                let Some(holder) = self.follow_seen(inner, id)? else {
                    return Ok(false);
                };
                for id in self.value_at(def, holder)?.ids() {
                    if self.may_pass(last, *id)? && self.meets(inside, *id)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
        }
    }

    /// Reports the fields to a running computation, and computes what is due in one go.
    pub(super) fn prepare(&mut self, plan: &Plan) -> Res<()> {
        for step in plan.steps() {
            self.observe(step.field)?;
            self.ensure_due(self.reg.def(step.field)?)?;
        }
        Ok(())
    }

    pub(super) fn ensure_due(&mut self, def: &FieldDef) -> Res<()> {
        let Some(due) = self.work.todo.get(&def.no) else {
            return Ok(());
        };
        let due: Vec<i64> = due.iter().copied().collect();
        self.ensure(def, &due)
    }

    /// The records that can pass, if an index says so, or `None` for all. Most conditions have a part that few records
    /// meet, and then the long lists of the other parts are never collected. Where many can pass, looking at each
    /// record is quicker than collecting them.
    pub(super) fn few_candidates(&self, plan: &Plan, all: usize) -> Res<Option<Vec<i64>>> {
        for most in [100, 10_000, all.wrapping_div(4)] {
            let found = self.candidates(plan, most)?;
            if found.is_some() || all <= most {
                return Ok(found);
            }
        }
        Ok(None)
    }

    /// The records that can pass, if an index says so, and maybe some more. The smallest such list, or `None` if that would be more than
    /// `most`, for which it isn't worth the way.
    fn candidates(&self, plan: &Plan, most: usize) -> Res<Option<Vec<i64>>> {
        let parts = match plan {
            Plan::Every(parts) => parts.as_slice(),
            _ => std::slice::from_ref(plan),
        };
        let mut best: Option<Vec<i64>> = None;
        for part in parts {
            let most = best.as_ref().map_or(most, Vec::len);
            let found = match part {
                Plan::Test {
                    path,
                    test: Test::In(values),
                } => self.having(path, values, most)?,
                Plan::Test { path, .. } => match path.as_slice() {
                    [step] => self.within(parts, *step, most)?,
                    _ => None,
                },
                Plan::Exists { path, inside } => match self.candidates(inside, most)? {
                    Some(ids) => self.owners_along(path, &ids, most)?,
                    None => None,
                },
                _ => None,
            };
            if let Some(found) = found
                && best.as_ref().is_none_or(|best| found.len() < best.len())
            {
                best = Some(found);
            }
        }
        Ok(best)
    }

    /// The records within all limits that these parts set for the values of one field, and maybe some more.
    fn within(&self, parts: &[Plan], step: Step, most: usize) -> Res<Option<Vec<i64>>> {
        let def = self.reg.def(step.field)?;
        let Some(slot) = def.slot else {
            return Ok(None);
        };
        let mut from = &Value::Null;
        let mut to: Option<&Value> = None;
        for part in parts {
            let Plan::Test { path, test } = part else {
                continue;
            };
            if path.as_slice() != [step] {
                continue;
            }
            match test {
                Test::Greater(limit) | Test::GreaterOrEqual(limit) => from = from.max(limit),
                Test::Less(limit) | Test::LessOrEqual(limit) => {
                    to = Some(to.map_or(limit, |to| to.min(limit)));
                }
                Test::In(_) | Test::Contains(_) | Test::StartsWith(_) => {}
            }
        }
        if to.is_none() && *from == Value::Null {
            return Ok(None);
        }
        // One more than is allowed tells that there are too many.
        let left = most.saturating_add(1);
        let table = self.store.table(def.model)?;
        let found = table.between(slot, from, to, left);
        Ok(found.filter(|found| found.len() <= most).map(|mut found| {
            found.sort();
            found
        }))
    }

    fn having(&self, path: &[Step], values: &[Value], most: usize) -> Res<Option<Vec<i64>>> {
        let Some((last, inner)) = path.split_last() else {
            return Ok(None);
        };
        let def = self.reg.def(last.field)?;
        let table = self.store.table(def.model)?;
        // An empty value at the end can also come from an empty link on the way, which no index knows.
        if !inner.is_empty() && values.contains(&def.kind.empty()) {
            return Ok(None);
        }
        let mut found = Vec::new();
        for value in values {
            match (value, def.slot) {
                (Value::Int(id), _) if def.kind == Kind::Id => {
                    found.extend(table.rows.has(*id).then_some(*id));
                }
                (value, Some(slot)) => {
                    // One more than is allowed tells that there are too many.
                    let left = most.saturating_sub(found.len()).saturating_add(1);
                    match table.having(slot, value, left) {
                        Some(ids) => found.extend(ids),
                        None => return Ok(None),
                    }
                }
                (_, None) => return Ok(None),
            }
            if found.len() > most {
                return Ok(None);
            }
        }
        found.sort();
        found.dedup();
        self.owners_along(inner, &found, most)
    }

    /// From records at the end of a path to those at its start, or `None` if a step has no index or leads to more than
    /// `most`.
    fn owners_along(&self, path: &[Step], ids: &[i64], most: usize) -> Res<Option<Vec<i64>>> {
        let mut back = Vec::new();
        for step in path.iter().rev() {
            let def = self.reg.def(step.field)?;
            back.push(match def.inverse {
                Some(inverse) => Back::Follow(inverse),
                None if def.indexed => Back::Owners(step.field),
                None => return Ok(None),
            });
        }
        self.walk_back(&back, ids, most)
    }
}

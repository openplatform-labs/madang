//! Turns dependency paths around: from a field that changes to what has to be computed or checked again.

use super::Linker;
use crate::def::registry::{Back, FieldNo, Trigger};
use mbase::{Error, Res};
use std::collections::BTreeSet;

/// How many computed fields that aren't stored may build on each other.
const MAX_DEPTH: usize = 32;

/// What is due when something on a path changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Due {
    Compute(usize),
    Check(usize),
}

impl Linker {
    pub(super) fn link_triggers(&mut self) {
        for no in 0..self.reg.computes.len() {
            let place = self.compute_name(no);
            let result = self.link_compute_triggers(no);
            self.keep(&place, result);
        }
    }

    fn link_compute_triggers(&mut self, no: usize) -> Res<()> {
        let compute = self.reg.compute_def(no)?;
        let paths = self.dep_paths(compute)?;
        let (_, reads) = self.declared_deps(compute)?;
        let mut known: BTreeSet<FieldNo> = compute.fields.iter().copied().collect();
        for read in reads {
            match self.reg.names.get(&read) {
                Some(model) => known.extend(self.reg.model_def(*model)?.fields.iter().copied()),
                None => known.extend(self.reg.walk(compute.model, &read)?),
            }
        }
        let fields = compute.fields.clone();
        let mut met = BTreeSet::new();
        for path in paths {
            self.cover(Due::Compute(no), &[], &path, 0, &mut met)?;
        }
        // Reading the currency is how an amount gets rounded.
        for field in &fields {
            let currency = &self.reg.def(*field)?.currency;
            known.extend(currency.iter().copied());
            if let Some(last) = currency.last() {
                let target = self.reg.target_of(self.reg.def(*last)?)?;
                known.insert(self.reg.named(self.reg.model_def(target)?, "rounding")?);
            }
        }
        known.extend(met);
        if let Some(compute) = self.reg.computes.get_mut(no) {
            compute.known = known;
        }
        Ok(())
    }

    /// Makes `due` depend on every step of `prefix` + `path`, where `prefix` is covered already. `met` collects the
    /// fields on the way.
    pub(super) fn cover(
        &mut self,
        due: Due,
        prefix: &[FieldNo],
        path: &[FieldNo],
        depth: usize,
        met: &mut BTreeSet<FieldNo>,
    ) -> Res<()> {
        if depth > MAX_DEPTH {
            return Err(Error::Bug(
                "저장하지 않는 계산 필드끼리의 의존이 너무 깊습니다. 하나를 stored()로 선언하십시오."
                    .to_string(),
            ));
        }
        let mut way = prefix.to_vec();
        let mut steps = path.iter().peekable();
        while let Some(step) = steps.next() {
            let def = self.reg.def(*step)?.clone();
            met.insert(*step);
            if let Some(inverse) = def.inverse {
                // The lines are found by their link, so a line that moves changes both of its documents.
                way.push(*step);
                met.insert(inverse);
                self.add_trigger(inverse, &way, due)?;
            } else if def.stored {
                self.add_trigger(*step, &way, due)?;
                way.push(*step);
            } else if let Some(compute) = def.compute {
                if steps.peek().is_some() {
                    return Err(Error::Bug(format!(
                        "의존 경로 중간의 {}은(는) 저장하는 필드여야 합니다.",
                        self.reg.full_name(&def)
                    )));
                }
                let compute = self.reg.compute_def(compute)?;
                for below in self.dep_paths(compute)? {
                    self.cover(due, &way, &below, depth.saturating_add(1), met)?;
                }
            }
        }
        Ok(())
    }

    fn add_trigger(&mut self, field: FieldNo, way: &[FieldNo], due: Due) -> Res<()> {
        let (fields, checks) = match due {
            Due::Compute(no) => {
                let compute = self.reg.compute_def(no)?;
                if !compute.stored {
                    return Ok(());
                }
                (compute.fields.clone(), Vec::new())
            }
            Due::Check(no) => (Vec::new(), vec![no]),
        };
        let mut back = Vec::new();
        for step in way {
            let def = self.reg.def(*step)?;
            back.push(match def.inverse {
                Some(inverse) => Back::Follow(inverse),
                None if def.indexed => Back::Owners(*step),
                None => {
                    return Err(Error::Bug(format!(
                        "{}에서는 되짚어 갈 수 없습니다.",
                        self.reg.full_name(def)
                    )));
                }
            });
        }
        back.reverse();
        self.change_field(field, |def| merge(&mut def.triggers, back, fields, checks));
        Ok(())
    }

    /// What a new or a deleted record changes elsewhere: the triggers of all its fields that lead to other records
    /// through its own links. No record points to a new one yet, and links to a deleted one are cut one by one.
    pub(super) fn link_arrivals(&mut self) {
        for place in self.model_numbers() {
            let slots = self.reg.model_def(place).map(|model| model.slots.clone());
            let mut arrivals = Vec::new();
            for field in slots.unwrap_or_default() {
                let triggers = self.reg.def(field).map(|def| def.triggers.clone());
                for trigger in triggers.unwrap_or_default() {
                    if matches!(trigger.back.first(), Some(Back::Follow(_))) {
                        merge(&mut arrivals, trigger.back, trigger.fields, trigger.checks);
                    }
                }
            }
            if let Some(model) = self.reg.models.get_mut(place.0) {
                model.arrivals = arrivals;
            }
        }
    }
}

/// One trigger for each way back, so that it is walked only once.
fn merge(triggers: &mut Vec<Trigger>, back: Vec<Back>, fields: Vec<FieldNo>, checks: Vec<usize>) {
    match triggers.iter_mut().find(|trigger| trigger.back == back) {
        Some(trigger) => {
            trigger.fields.extend(fields);
            trigger.fields.sort();
            trigger.fields.dedup();
            trigger.checks.extend(checks);
            trigger.checks.sort();
            trigger.checks.dedup();
        }
        None => triggers.push(Trigger {
            back,
            fields,
            checks,
        }),
    }
}

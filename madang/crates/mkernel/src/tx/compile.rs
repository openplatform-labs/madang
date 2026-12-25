//! From a condition as modules write it to a `Plan`.

use super::Tx;
use super::plan::{Plan, Test};
use crate::def::kind::Kind;
use crate::def::registry::{FieldDef, ModelNo, Step};
use crate::domain::{Domain, Op, Operand};
use crate::store::no_slot;
use crate::vals::{Input, Vals};
use crate::value::Value;
use mbase::text::Needle;
use mbase::{Error, Res};
use std::collections::BTreeSet;

const MAX_DEPTH: usize = 64;

/// The record whose fields `this("...")` stands for.
#[derive(Clone, Copy)]
pub(super) enum This<'v> {
    None,
    Record(ModelNo, i64),
    /// What is on a form.
    Form(ModelNo, &'v Vals),
}

/// Where a part of a condition stands.
#[derive(Clone, Copy)]
struct Place<'v> {
    this: This<'v>,
    depth: usize,
    /// Inside of `Domain::Trusted`.
    is_trusted: bool,
}

impl<'a> Tx<'a> {
    pub(super) fn compile(&mut self, model: ModelNo, domain: &Domain, this: This) -> Res<Plan> {
        let place = Place {
            this,
            depth: 0,
            is_trusted: false,
        };
        self.compile_part(model, domain, place)
    }

    fn compile_part(&mut self, model: ModelNo, domain: &Domain, place: Place) -> Res<Plan> {
        if place.depth > MAX_DEPTH {
            return Err(Error::Bug("a condition is nested too deeply".to_string()));
        }
        let below = Place {
            depth: place.depth.saturating_add(1),
            ..place
        };
        match domain {
            Domain::All => Ok(Plan::Always(true)),
            Domain::Nothing => Ok(Plan::Always(false)),
            Domain::Not(inner) => Ok(self.compile_part(model, inner, below)?.negate()),
            Domain::Trusted(inner) => {
                let below = Place {
                    is_trusted: true,
                    ..below
                };
                self.compile_part(model, inner, below)
            }
            Domain::And(parts) => {
                let mut plans = Vec::new();
                for part in parts {
                    plans.push(self.compile_part(model, part, below)?);
                }
                Ok(Plan::every(plans))
            }
            Domain::Or(parts) => {
                let mut plans = Vec::new();
                for part in parts {
                    plans.push(self.compile_part(model, part, below)?);
                }
                Ok(Plan::either(plans))
            }
            Domain::Test { path, op, value } => {
                let steps = self.steps(model, path, place)?;
                let last = self.last_of(&steps)?;
                let values = self.operand(value, last, place.this)?;
                self.compile_test(steps, last, *op, values)
            }
            Domain::Exists { path, inside } => {
                let mut steps = self.steps(model, path, place)?;
                let target = self.reg.target_of(self.last_of(&steps)?)?;
                let inside = self.compile_part(target, inside, below)?;
                if let Some(last) = steps.last_mut() {
                    last.guarded = !self.sudo;
                }
                self.exists_along(&steps, inside)
            }
            Domain::Allowed { path, access } => {
                let steps = self.steps(model, path, place)?;
                let target = self.reg.target_of(self.last_of(&steps)?)?;
                let inside = self.access_plan(target, *access)?;
                self.exists_along(&steps, (*inside).clone())
            }
        }
    }

    /// Someone who can't see a field must not find out its value by searching for it.
    pub(super) fn visible_steps(&mut self, model: ModelNo, path: &str) -> Res<Vec<Step>> {
        let way = self.reg.way(model, path)?;
        for field in &way.named {
            self.check_field(self.reg.def(*field)?)?;
        }
        Ok(self.guarded(way.steps))
    }

    fn steps(&mut self, model: ModelNo, path: &str, place: Place) -> Res<Vec<Step>> {
        if place.is_trusted {
            let way = self.reg.way(model, path)?;
            Ok(self.guarded(way.steps))
        } else {
            self.visible_steps(model, path)
        }
    }

    /// Access rules look at everything, whoever meets them later.
    fn guarded(&self, mut steps: Vec<Step>) -> Vec<Step> {
        if self.sudo {
            for step in &mut steps {
                step.guarded = false;
            }
        }
        steps
    }

    fn last_of(&self, steps: &[Step]) -> Res<&'a FieldDef> {
        let last = steps.last();
        self.reg.def(
            last.ok_or_else(|| Error::Bug("empty path".to_string()))?
                .field,
        )
    }

    fn compile_test(
        &mut self,
        steps: Vec<Step>,
        last: &FieldDef,
        op: Op,
        values: Vec<Value>,
    ) -> Res<Plan> {
        if last.kind.is_x2many() {
            return self.compile_x2many_test(&steps, last, op, values);
        }
        let first = values.first().cloned().unwrap_or_default();
        let test = match op {
            Op::In => {
                let mut accepted = BTreeSet::new();
                for value in values {
                    accepted.insert(accept(last, value)?);
                }
                if accepted.is_empty() {
                    return Ok(Plan::Always(false));
                }
                Test::In(accepted.into_iter().collect())
            }
            Op::Less => Test::Less(limit(last, first)?),
            Op::LessOrEqual => Test::LessOrEqual(limit(last, first)?),
            Op::Greater => Test::Greater(limit(last, first)?),
            Op::GreaterOrEqual => Test::GreaterOrEqual(limit(last, first)?),
            Op::Contains | Op::StartsWith => {
                let test = text_test(op, first);
                let Some(target) = last.target else {
                    return self.test_along(steps, test);
                };
                // The text is in the title of the record that the link leads to.
                let mut steps = steps;
                let target = self.reg.model_def(target)?;
                if let Some(link) = steps.last_mut() {
                    link.guarded = target.private_names && !self.sudo;
                }
                match target.title {
                    Some(title) => {
                        let title = self.reg.def(title)?;
                        if title.is_alias() {
                            steps.extend(title.path.iter().copied().map(Step::free));
                        } else {
                            steps.push(Step::free(title.no));
                        }
                    }
                    None => return Ok(Plan::Always(false)),
                }
                return self.test_along(steps, test);
            }
            Op::Under | Op::Above => {
                let ids = self.family(last, op, &values)?;
                if ids.is_empty() {
                    return Ok(Plan::Always(false));
                }
                let mut accepted = BTreeSet::new();
                for id in ids {
                    accepted.insert(accept(last, Value::Int(id))?);
                }
                Test::In(accepted.into_iter().collect())
            }
        };
        self.test_along(steps, test)
    }

    /// `eq` on an x2many means that this record is among them.
    fn compile_x2many_test(
        &mut self,
        steps: &[Step],
        last: &FieldDef,
        op: Op,
        values: Vec<Value>,
    ) -> Res<Plan> {
        let target = self.reg.target_of(last)?;
        let mut steps = steps.to_vec();
        if let Some(last) = steps.last_mut() {
            last.guarded = !self.sudo;
        }
        let steps = steps.as_slice();
        let id = self.reg.way(target, "id")?.steps;
        let mut parts = Vec::new();
        if op == Op::In {
            let mut ids = BTreeSet::new();
            for value in values {
                match value {
                    Value::Int(id) | Value::Ref(id) => {
                        ids.insert(Value::Int(id));
                    }
                    value if value.is_empty() => {
                        let some = self.exists_along(steps, Plan::Always(true))?;
                        parts.push(some.negate());
                    }
                    other => return Err(misfit(last, &other)),
                }
            }
            if !ids.is_empty() {
                let test = Test::In(ids.into_iter().collect());
                parts.push(self.exists_along(steps, Plan::Test { path: id, test })?);
            }
            return Ok(Plan::either(parts));
        }
        let id_def = self.last_of(&id)?;
        let inside = match op {
            Op::Under | Op::Above => self.compile_test(id, id_def, op, values)?,
            Op::Contains | Op::StartsWith => {
                let title = self.reg.model_def(target)?.title;
                let test = text_test(op, values.first().cloned().unwrap_or_default());
                match title.map(|title| self.reg.def(title)).transpose()? {
                    Some(title) if title.is_alias() => {
                        let path = title.path.iter().copied().map(Step::free).collect();
                        self.test_along(path, test)?
                    }
                    Some(title) => self.test_along(vec![Step::free(title.no)], test)?,
                    None => Plan::Always(false),
                }
            }
            _ => return Err(misfit(last, &values.first().cloned().unwrap_or_default())),
        };
        self.exists_along(steps, inside)
    }

    /// Splits a path at each x2many, since the rest of the path is about one of its records.
    fn test_along(&self, steps: Vec<Step>, test: Test) -> Res<Plan> {
        let mut start = Vec::new();
        let mut rest = steps.iter();
        while let Some(step) = rest.next() {
            start.push(*step);
            if self.reg.def(step.field)?.kind.is_x2many() {
                let inside = self.test_along(rest.copied().collect(), test)?;
                return Ok(Plan::Exists {
                    path: start,
                    inside: Box::new(inside),
                });
            }
        }
        Ok(Plan::Test { path: start, test })
    }

    fn exists_along(&self, steps: &[Step], inside: Plan) -> Res<Plan> {
        if matches!(inside, Plan::Always(false)) {
            return Ok(inside);
        }
        let mut plan = inside;
        let mut path: Vec<Step> = Vec::new();
        for (place, step) in steps.iter().enumerate().rev() {
            path.insert(0, *step);
            let before = place.checked_sub(1).and_then(|before| steps.get(before));
            let splits = match before {
                Some(before) => self.reg.def(before.field)?.kind.is_x2many(),
                None => true,
            };
            if splits {
                plan = Plan::Exists {
                    path: std::mem::take(&mut path),
                    inside: Box::new(plan),
                };
            }
        }
        Ok(plan)
    }

    pub(super) fn operand(
        &mut self,
        operand: &Operand,
        def: &FieldDef,
        this: This,
    ) -> Res<Vec<Value>> {
        Ok(match operand {
            Operand::Value(value) => vec![value.clone()],
            Operand::OneOf(values) => values.clone(),
            Operand::Me => vec![Value::Int(self.uid)],
            Operand::MyCompany => vec![Value::from(self.company)],
            Operand::MyCompanies => self.companies.iter().map(|id| Value::Int(*id)).collect(),
            Operand::Today => vec![Value::Date(self.today())],
            Operand::Now => vec![Value::DateTime(self.now)],
            Operand::This(path) => {
                let value = match this {
                    This::Record(model, id) => {
                        let steps = self.reg.walk(model, path)?;
                        self.value_along(&steps, id)?
                    }
                    This::Form(model, vals) => self.form_value(model, vals, path)?,
                    This::None => {
                        let text =
                            format!("{} is compared to this({path}) without a record", def.name);
                        return Err(Error::Bug(text));
                    }
                };
                match value {
                    Value::Refs(ids) => ids.into_iter().map(Value::Int).collect(),
                    Value::Ref(id) => vec![Value::Int(id)],
                    value => vec![value],
                }
            }
        })
    }

    /// A field on a form, or a field of the record that a many2one on the form has chosen. If the form says what is at the
    /// end of the path, that counts: a line of an unsaved document can't look it up.
    fn form_value(&mut self, model: ModelNo, vals: &Vals, path: &str) -> Res<Value> {
        if path.contains('.')
            && let Some(Input::Value(value)) = vals.get(path)
        {
            return Ok(value.clone());
        }
        let (name, rest) = match path.split_once('.') {
            Some((name, rest)) => (name, Some(rest)),
            None => (path, None),
        };
        let def = self
            .reg
            .def(self.reg.named(self.reg.model_def(model)?, name)?)?;
        let value = def.kind.accept(vals.value(name))?;
        let Some(rest) = rest else {
            return Ok(value);
        };
        let steps = self.reg.walk(self.reg.target_of(def)?, rest)?;
        match value {
            Value::Ref(id) => self.value_along(&steps, id),
            _ => Ok(Value::Null),
        }
    }

    /// The records of a tree that are under or above any of these, themselves included.
    fn family(&mut self, def: &FieldDef, op: Op, values: &[Value]) -> Res<BTreeSet<i64>> {
        let tree = if def.kind == Kind::Id {
            def.model
        } else {
            self.reg.target_of(def)?
        };
        let model = self.reg.model_def(tree)?;
        let parent = model
            .parent
            .ok_or_else(|| Error::Bug(format!("{} is not a tree", model.name)))?;
        let parent = self.reg.def(parent)?;
        self.ensure_due(parent)?;
        let slot = parent.slot.ok_or_else(|| no_slot(parent.name.as_str()))?;
        let mut found = BTreeSet::new();
        let mut open = Vec::new();
        for value in values {
            if let Value::Int(id) | Value::Ref(id) = value
                && self.has_row(tree, *id)?
            {
                open.push(*id);
            }
        }
        if op == Op::Above {
            for id in open {
                found.extend(self.ancestors(parent, id)?);
            }
            return Ok(found);
        }
        let table = self.store.table(tree)?;
        while let Some(id) = open.pop() {
            if found.insert(id) {
                open.extend(table.owners(slot, id));
            }
        }
        Ok(found)
    }
}

/// A record is given by its id, whether for a many2one or for the field `id`.
fn accept(def: &FieldDef, value: Value) -> Res<Value> {
    match (&def.kind, value) {
        (Kind::Id, Value::Ref(id)) => Ok(Value::Int(id)),
        (Kind::Choice(_), Value::Text(key)) => Ok(Value::Text(key)),
        // Not rounded, since a value between two steps equals none that is stored.
        (Kind::Dec { .. }, Value::Dec(value)) => Ok(Value::Dec(value)),
        (kind, value) => kind.accept(value).map_err(|_| misfit(def, &Value::Null)),
    }
}

/// A limit that is empty stays empty, so that nothing compares to it.
fn limit(def: &FieldDef, value: Value) -> Res<Value> {
    if value == Value::Null {
        Ok(value)
    } else {
        accept(def, value)
    }
}

fn text_test(op: Op, value: Value) -> Test {
    let text = match value {
        Value::Text(text) => text,
        _ => String::new(),
    };
    if op == Op::Contains {
        Test::Contains(Needle::new(&text))
    } else {
        Test::StartsWith(text)
    }
}

fn misfit(def: &FieldDef, value: &Value) -> Error {
    Error::Bug(format!("{} cannot be compared to {value:?}", def.name))
}

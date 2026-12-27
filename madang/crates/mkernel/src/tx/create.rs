use super::compile::This;
use super::split::Split;
use super::{Mode, Tx};
use crate::def::field::DefaultSpec;
use crate::def::kind::Kind;
use crate::def::registry::{FieldDef, FieldNo, ModelDef};
use crate::def::rules::Access;
use crate::vals::Vals;
use crate::value::Value;
use mbase::{Error, Res};

impl<'a> Tx<'a> {
    /// Makes a record with all that `vals` gives, lines included, and with the defaults for the rest.
    pub fn create(&mut self, model: &str, vals: Vals) -> Res<i64> {
        let model = self.reg.model(model)?;
        self.op(|tx| tx.create_in(model, vals))
    }

    /// The same for many at once, whose hooks then run together.
    pub fn create_many(&mut self, model: &str, rows: Vec<Vals>) -> Res<Vec<i64>> {
        let model = self.reg.model(model)?;
        self.op(|tx| {
            let mut ids = Vec::new();
            for vals in rows {
                ids.push(tx.create_in(model, vals)?);
            }
            Ok(ids)
        })
    }

    pub(super) fn create_in(&mut self, model: &'a ModelDef, vals: Vals) -> Res<i64> {
        if !self.may_no(model.no, Access::Create)? {
            return Err(self.no_access(model, Access::Create));
        }
        let mut split = self.split(model, vals)?;
        for (def, value) in &split.own {
            self.check_choice(def, &Value::Null, value)?;
        }
        let typed = split.own.len();
        self.add_defaults(model, &mut split)?;
        self.create_delegates(model, &mut split)?;
        let mut given = Vec::new();
        for (def, _) in &split.own {
            if def.compute.is_some() {
                given.push(*def);
            }
        }
        let row = self.new_row(model, &split)?;
        let id = self.add_row(model, row, &given)?;
        self.shielded(&given, &[id], |tx| {
            for (place, (def, value)) in split.own.iter().enumerate() {
                if place < typed {
                    tx.note_written(def, id);
                } else if tx.mode == Mode::Draft {
                    tx.work.defaulted.insert((def.no, id));
                }
                if let Kind::Money { .. } = def.kind {
                    let value = tx.rounded(def, id, value.clone())?;
                    tx.work.unborn.insert((def.no, id));
                    tx.put(def, id, value)?;
                    tx.work.unborn.remove(&(def.no, id));
                }
            }
            for (def, commands) in std::mem::take(&mut split.lines) {
                tx.change_lines(def, id, commands)?;
            }
            tx.write_elsewhere(id, &split)?;
            tx.run_inverse(id, &split)
        })?;
        if self.mode == Mode::Draft {
            return Ok(id);
        }
        if let Err(refused) = self.check_records(model.no, &[id], Access::Create) {
            // Rights may follow from a link. While it is empty, that is what the user has to be told.
            self.sudo(|tx| tx.check_links_filled(model, id))?;
            return Err(refused);
        }
        for hook in &model.on_create {
            self.work.hooks.entry(*hook).or_default().insert(id);
        }
        Ok(id)
    }

    fn new_row(&self, model: &ModelDef, split: &Split) -> Res<Vec<Value>> {
        let mut row = Vec::new();
        for field in &model.slots {
            row.push(self.reg.def(*field)?.kind.empty());
        }
        let user = Value::Ref(self.uid);
        let now = Value::DateTime(self.now);
        // As `automatic_fields` orders them, after the id.
        let automatic = [Value::Int(self.seq()), user.clone(), now.clone(), user, now];
        for (cell, value) in row.iter_mut().skip(1).zip(automatic) {
            *cell = value;
        }
        for (def, value) in &split.own {
            if let Some(cell) = def.slot.and_then(|slot| row.get_mut(slot)) {
                *cell = value.clone();
            }
        }
        Ok(row)
    }

    fn add_defaults(&mut self, model: &ModelDef, split: &mut Split<'a>) -> Res<()> {
        let mut numbers = Vec::new();
        for field in &model.fields {
            let def = self.reg.def(*field)?;
            let Some(default) = &def.default else {
                continue;
            };
            if is_given(split, *field) {
                continue;
            }
            let value = match default {
                DefaultSpec::Is(operand) => {
                    let values = self.operand(operand, def, This::None)?;
                    whole(def, values)
                }
                DefaultSpec::From(run) => self.sudo(|tx| run(tx))?,
                DefaultSpec::Script(no) => self.call_default(*no)?,
                DefaultSpec::Number(code) => {
                    numbers.push((def, code));
                    continue;
                }
            };
            split.own.push((def, def.kind.accept(value)?));
        }
        // A number given out in a draft would be another one than that of the saved record.
        if numbers.is_empty() || self.mode == Mode::Draft {
            return Ok(());
        }
        let own_company = |(def, value): &(&FieldDef, Value)| {
            value.as_ref_id().filter(|_| model.company == Some(def.no))
        };
        let company = split.own.iter().find_map(own_company);
        for (def, code) in numbers {
            let date = self.today();
            let number = self.in_company(company, |tx| tx.next_number(code, date))?;
            split.own.push((def, Value::Text(number)));
        }
        Ok(())
    }

    /// Makes the records that this one extends, from the values given for their fields.
    fn create_delegates(&mut self, model: &ModelDef, split: &mut Split<'a>) -> Res<()> {
        for link in &model.delegates {
            if is_given(split, *link) {
                continue;
            }
            let link = self.reg.def(*link)?;
            let parent = self.reg.model_def(self.reg.target_of(link)?)?;
            let mut vals = Vals::new();
            let mut others = std::collections::BTreeMap::new();
            for (way, fields) in std::mem::take(&mut split.elsewhere) {
                match way.split_first() {
                    Some((first, rest)) if *first == link.no => {
                        for (def, input) in fields {
                            vals.put(self.name_in(parent, rest, def)?, input);
                        }
                    }
                    _ => {
                        others.insert(way, fields);
                    }
                }
            }
            split.elsewhere = others;
            let id = self.op(|tx| tx.create_in(parent, vals))?;
            split.own.push((link, Value::Ref(id)));
        }
        Ok(())
    }

    /// What a model calls the field at the end of these links.
    fn name_in(&self, model: &'a ModelDef, way: &[FieldNo], last: &'a FieldDef) -> Res<&'a str> {
        if way.is_empty() {
            return Ok(last.name.as_str());
        }
        for field in &model.fields {
            let def = self.reg.def(*field)?;
            if let Some((shown, holder)) = def.path.split_last()
                && *shown == last.no
                && holder == way
            {
                return Ok(def.name.as_str());
            }
        }
        Err(Error::Bug(format!(
            "{} doesn't show {}",
            model.name,
            self.reg.full_name(last)
        )))
    }

    /// Runs `work` while the computed fields of these records keep the values that were given for them.
    pub(super) fn shielded<T, F: FnOnce(&mut Tx<'a>) -> Res<T>>(
        &mut self,
        fields: &[&FieldDef],
        ids: &[i64],
        work: F,
    ) -> Res<T> {
        if fields.is_empty() {
            return work(self);
        }
        self.shields.push(super::compute::Shield {
            fields: fields.iter().map(|def| def.no).collect(),
            ids: ids.iter().copied().collect(),
        });
        let result = work(self);
        self.shields.pop();
        result
    }
}

fn is_given(split: &Split, field: FieldNo) -> bool {
    split.own.iter().any(|(def, _)| def.no == field)
        || split.lines.iter().any(|(def, _)| def.no == field)
}

/// The values of an operand as the value of a field.
pub(super) fn whole(def: &FieldDef, values: Vec<Value>) -> Value {
    if !def.kind.is_x2many() {
        return values.into_iter().next().unwrap_or_default();
    }
    let mut ids = Vec::new();
    for value in &values {
        match value {
            Value::Int(id) => ids.push(*id),
            other => ids.extend_from_slice(other.ids()),
        }
    }
    Value::Refs(ids)
}

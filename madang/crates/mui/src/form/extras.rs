//! The section of a form for what the company has added. The browser has these values among the others, at
//! `paths::draft`, so a form that isn't saved keeps them too; the kernel knows nothing of them until they are saved.

use super::change::{Changes, Where, Wrong};
use crate::a2ui::{At, Field, Id, InputField, Section, Ui, token};
use crate::extras::{self, SECTION, key};
use crate::place::Place;
use crate::{act, paths};
use mbase::{Error, Json, Res};
use mkernel::{Extra, Tx, Value};
use std::collections::BTreeMap;

/// Those of one document with their values.
#[derive(Debug, Clone, Default)]
pub struct Extras {
    pub all: Vec<Extra>,
    pub values: BTreeMap<i64, Value>,
}

impl Extras {
    /// As they are saved.
    pub fn saved(tx: &mut Tx, model: &str, id: Option<i64>) -> Res<Extras> {
        let mut found = Extras {
            all: tx.extras_of(model, id)?,
            values: BTreeMap::new(),
        };
        if let Some(id) = id {
            for extra in &found.all {
                let value = tx.extra_values(model, extra, &[id])?;
                found
                    .values
                    .extend(value.into_iter().map(|it| (extra.id, it)));
            }
        }
        Ok(found)
    }

    /// What the browser has in them. One that isn't there any more, or never was for this document, is named by nobody.
    pub fn sent(
        tx: &mut Tx,
        model: &str,
        id: Option<i64>,
        sent: &Json,
        changes: &mut Changes,
    ) -> Res<Extras> {
        let mut found = Extras::saved(tx, model, id)?;
        for (name, value) in sent.as_obj().unwrap_or(&[]) {
            if !extras::is_key(name) {
                continue;
            }
            let Some(extra) = found.all.iter().find(|extra| key(extra) == *name) else {
                changes.refuse(SECTION);
                continue;
            };
            match extras::read(tx, extra, value) {
                Ok(value) => {
                    found.values.insert(extra.id, value);
                }
                Err(Error::Invalid(text)) => changes.wrong.push(Wrong {
                    at: Where::Field(name.clone()),
                    text,
                    typed: Some(value.clone()),
                }),
                Err(Error::Overflow) => changes.wrong.push(Wrong {
                    at: Where::Field(name.clone()),
                    text: "너무 큰 수입니다.".to_string(),
                    typed: Some(value.clone()),
                }),
                Err(error) => return Err(error),
            }
        }
        Ok(found)
    }

    /// Writes them with the document. The kernel leaves alone what is the same.
    pub fn save(&self, tx: &mut Tx, model: &str, id: i64) -> Res<()> {
        if self.all.is_empty() {
            return Ok(());
        }
        // A new document may have become one of another company, where nothing was put into these.
        let there = tx.extras_of(model, Some(id))?;
        let mut values = Vec::new();
        for (extra, value) in &self.values {
            if !value.is_empty() || there.iter().any(|it| it.id == *extra) {
                values.push((*extra, value.clone()));
            }
        }
        tx.set_extras(model, id, values)
    }

    /// The inputs. `shown` gets what stands at `paths::draft`.
    pub fn inputs(
        &self,
        ui: &mut Ui,
        here: &Place,
        wrong: &[Wrong],
        shown: &mut Vec<(String, Json)>,
    ) -> Option<Id> {
        let mut inputs = Vec::new();
        for extra in &self.all {
            let name = key(extra);
            let value = self.values.get(&extra.id).unwrap_or(&Value::Null);
            let value = extras::write(value);
            shown.push((name.clone(), value.clone()));
            let is_here = |wrong: &&Wrong| matches!(&wrong.at, Where::Field(at) if *at == name);
            let typed = wrong.iter().filter(is_here).find_map(|it| it.typed.clone());
            ui.put(paths::draft::<Json>(&name), typed.unwrap_or(value));
            let mut input = InputField::new(extra.name.as_str(), paths::draft::<String>(&name))
                .kind(extras::input_kind(extra))
                .error(paths::error(&name))
                .on_change(act::change(here, &name));
            if !extra.options().is_empty() {
                let at = At::new(&format!("/options/{}", token(&name)));
                input = input.options(ui.put(at, extras::options(extra)));
            }
            inputs.push(ui.add(&name, input));
        }
        framed(ui, inputs)
    }
}

/// To read. The names of those that are empty go to `empty`.
pub fn reading(
    tx: &mut Tx,
    ui: &mut Ui,
    model: &str,
    id: i64,
    empty: &mut Vec<String>,
) -> Res<Option<Id>> {
    let found = Extras::saved(tx, model, Some(id))?;
    let mut fields = Vec::new();
    for extra in &found.all {
        let value = found.values.get(&extra.id).unwrap_or(&Value::Null);
        let text = extras::shown(extra, value);
        if text.is_empty() {
            empty.push(extra.name.clone());
            continue;
        }
        let name = key(extra);
        let at = At::new(&format!("/shown/{}", token(&name)));
        let field = Field::new(extra.name.as_str())
            .value(ui.put(at, text))
            .kind(extras::field_kind(extra));
        fields.push(ui.add(&name, field));
    }
    Ok(framed(ui, fields))
}

fn framed(ui: &mut Ui, inside: Vec<Id>) -> Option<Id> {
    if inside.is_empty() {
        return None;
    }
    let frame = Section::new(inside).columns(2usize).title(SECTION);
    Some(ui.add("section_of_extras", frame))
}

//! Turns the declarations of all modules into a `Registry`, or into a list of everything that is wrong with them.

mod ask;
mod automations;
mod checks;
mod computes;
mod domains;
mod extras;
mod fields;
mod inherit;
mod models;
mod relations;
mod triggers;

use crate::def::builder::Builder;
use crate::def::registry::{FieldDef, FieldNo, ModelNo, Registry};
use crate::def::spec::ModelSpec;
use mbase::{Error, Res};

pub(crate) use models::{SortText, sort_keys, sort_names};

/// The registry so far. The specs keep their place, so `ModelNo` finds both.
pub(crate) struct Linker {
    specs: Vec<ModelSpec>,
    reg: Registry,
    problems: Vec<String>,
}

pub(crate) fn build(builder: Builder) -> Res<Registry> {
    let mut rules = std::collections::BTreeMap::new();
    for rule in builder.rules {
        rules.insert(rule.key.clone(), rule);
    }
    let mut linker = Linker {
        specs: builder.models,
        reg: Registry {
            groups: builder.groups,
            rules,
            sequences: builder.sequences,
            seeds: builder.seeds,
            scripts: builder.scripts,
            sources: builder.sources,
            offers: builder.offers,
            tallies: builder.tallies,
            joints: builder.joints,
            automations: builder.automations,
            extras: builder.extras,
            receivers: builder.receivers,
            services: builder.services,
            secrets: builder.secrets,
            court: builder.court,
            ..Registry::default()
        },
        problems: builder.problems,
    };
    linker.mark_grouped();
    linker.inherit();
    linker.number_fields();
    linker.link_relations();
    // What follows walks along relations, so a broken one would only be reported again and again.
    linker.report()?;
    linker.place_fields();
    linker.link_models();
    linker.link_computes();
    linker.report()?;
    linker.link_triggers();
    linker.link_checks();
    linker.check_rules();
    linker.check_automations();
    linker.check_extras();
    linker.report()?;
    Ok(linker.reg)
}

impl Linker {
    fn report(&self) -> Res<()> {
        if self.problems.is_empty() {
            Ok(())
        } else {
            Err(Error::Bug(self.problems.join("\n")))
        }
    }

    fn problem(&mut self, place: &str, text: &str) {
        self.problems.push(format!("{place}: {text}"));
    }

    /// Keeps the value, or the reason why there is none.
    fn keep<T>(&mut self, place: &str, result: Res<T>) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(error) => {
                let text = match error {
                    Error::Bug(text) | Error::Invalid(text) => text,
                    other => other.to_string(),
                };
                self.problem(place, &text);
                None
            }
        }
    }

    fn model_numbers(&self) -> Vec<ModelNo> {
        (0..self.specs.len()).map(ModelNo).collect()
    }

    fn field_numbers(&self) -> Vec<FieldNo> {
        (0..self.reg.fields.len()).map(FieldNo).collect()
    }

    fn spec(&self, model: ModelNo) -> Res<&ModelSpec> {
        self.specs
            .get(model.0)
            .ok_or_else(|| Error::Bug(format!("there is no model {}", model.0)))
    }

    fn change_field<F: FnOnce(&mut FieldDef)>(&mut self, no: FieldNo, change: F) {
        if let Some(def) = self.reg.fields.get_mut(no.0) {
            change(def);
        }
    }
}

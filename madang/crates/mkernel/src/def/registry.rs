//! The declarations after they were checked and linked. Nothing here changes while the program runs.

use super::action::Action;
use super::automation::Automation;
use super::extras::ExtraPlace;
use super::field::{DefaultSpec, OnDelete};
use super::kind::Kind;
use super::offer::Offer;
use super::receiver::Receiver;
use super::rules::{GroupSpec, RuleSpec, Sequence};
use super::script::{Batch, Court, Script, Source, Start};
use super::service::Service;
use super::spec::{BatchFn, InverseFn, RecordFn, Talks};
use super::tally::{Joint, Tally, TallyPlace};
use crate::domain::Domain;
use mbase::{Error, Res};
use std::collections::{BTreeMap, BTreeSet};

/// How many fields a path may name.
const MAX_PATH: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ModelNo(pub usize);

/// Counts over all models, so it says the model too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct FieldNo(pub usize);

#[derive(Debug, Default)]
pub struct Registry {
    pub(crate) models: Vec<ModelDef>,
    pub(crate) fields: Vec<FieldDef>,
    pub(crate) names: BTreeMap<String, ModelNo>,
    pub(crate) computes: Vec<ComputeDef>,
    pub(crate) checks: Vec<CheckDef>,
    pub(crate) hooks: Vec<HookDef>,
    pub(crate) groups: Vec<GroupSpec>,
    pub(crate) rules: BTreeMap<String, RuleSpec>,
    pub(crate) sequences: Vec<Sequence>,
    pub(crate) seeds: Vec<Start>,
    pub(crate) scripts: Vec<Script>,
    pub(crate) sources: Vec<Source>,
    pub(crate) offers: BTreeMap<String, Offer>,
    /// By model.
    pub(crate) tallies: BTreeMap<String, TallyPlace>,
    pub(crate) joints: Vec<Joint>,
    pub(crate) automations: Vec<Automation>,
    /// By the model.
    pub(crate) extras: BTreeMap<String, ExtraPlace>,
    pub(crate) receivers: BTreeMap<String, Receiver>,
    pub(crate) services: BTreeMap<String, Service>,
    /// See `Builder::secret`. By model and field.
    pub(crate) secrets: BTreeSet<(String, String)>,
    pub(crate) court: Court,
}

#[derive(Debug)]
pub struct ModelDef {
    pub name: String,
    pub label: String,
    /// Keeps a history that `Tx::history` reads.
    pub logged: bool,
    /// See `ModelBuilder::history_for`.
    pub(crate) history_groups: Vec<String>,
    /// See `ModelBuilder::private_names`.
    pub(crate) private_names: bool,
    /// See `ModelBuilder::closed`.
    pub(crate) closed: bool,
    /// See `ModelBuilder::talks_for`.
    pub(crate) talks: Option<Talks>,
    pub actions: Vec<Action>,
    pub(crate) no: ModelNo,
    pub(crate) names: BTreeMap<String, FieldNo>,
    /// In the order of their declaration.
    pub(crate) fields: Vec<FieldNo>,
    /// The stored fields, by their place in a row.
    pub(crate) slots: Vec<FieldNo>,
    pub(crate) order_text: String,
    pub(crate) order: Vec<SortKey>,
    pub(crate) title: Option<FieldNo>,
    pub(crate) search_by: Vec<String>,
    pub(crate) company: Option<FieldNo>,
    pub(crate) active: Option<FieldNo>,
    pub(crate) parent: Option<FieldNo>,
    pub(crate) delegates: Vec<FieldNo>,
    /// The stored relations of all models that point here.
    pub(crate) incoming: Vec<FieldNo>,
    pub(crate) uniques: Vec<UniqueDef>,
    pub(crate) checks: Vec<usize>,
    /// What a new or deleted record changes in other records.
    pub(crate) arrivals: Vec<Trigger>,
    pub(crate) onchanges: Vec<(Vec<FieldNo>, RecordFn)>,
    pub(crate) on_create: Vec<usize>,
    pub(crate) on_delete: Vec<BatchFn>,
    pub(crate) before: Vec<(String, BatchFn)>,
    pub(crate) after: Vec<(String, BatchFn)>,
}

#[derive(Debug, Clone)]
pub struct FieldDef {
    pub name: String,
    pub label: String,
    pub help: String,
    /// For a related field, the kind of the field that it shows.
    pub kind: Kind,
    pub required: bool,
    /// Users can't edit it.
    pub readonly: bool,
    pub stored: bool,
    pub tracked: bool,
    /// Digits after the point to show, if it isn't all of them.
    pub shown: Option<usize>,
    /// Which records a relation may choose.
    pub limit: Option<Domain>,
    /// Who may see it. `None` is everybody.
    pub(crate) groups: Option<Vec<String>>,
    pub(crate) no: FieldNo,
    pub(crate) model: ModelNo,
    /// Its place in a row, if it is stored.
    pub(crate) slot: Option<usize>,
    pub(crate) indexed: bool,
    pub(crate) copied: bool,
    pub(crate) carried: bool,
    /// Code may write it.
    pub(crate) writable: bool,
    pub(crate) default: Option<DefaultSpec>,
    pub(crate) target: Option<ModelNo>,
    pub(crate) inverse: Option<FieldNo>,
    /// Where the currency of an amount is.
    pub(crate) currency: Vec<FieldNo>,
    /// The way to the field that a related field shows, without other related fields on it.
    pub(crate) path: Vec<FieldNo>,
    pub(crate) compute: Option<usize>,
    pub(crate) invert: Option<InverseFn>,
    pub(crate) on_delete: OnDelete,
    pub(crate) delegate: bool,
    pub(crate) check_company: bool,
    pub(crate) triggers: Vec<Trigger>,
    pub(crate) hooks: Vec<usize>,
}

/// A path as somebody wrote it, with its names looked up.
#[derive(Debug, Clone)]
pub(crate) struct Way {
    /// The fields as they are named. Their groups decide who may use the path.
    pub named: Vec<FieldNo>,
    /// The fields to walk along, where a related field stands for the path that it shows.
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Step {
    pub field: FieldNo,
    /// The path itself goes on in the record that this leads to, so the user has to be able to read that one too. What
    /// a related field shows is left to the module that declares it.
    pub guarded: bool,
}

/// If a field changes on some records, then `fields` and `checks` are due on the records that `back` leads to.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Trigger {
    pub back: Vec<Back>,
    pub fields: Vec<FieldNo>,
    pub checks: Vec<usize>,
}

/// One step of a dependency path, taken from its end to its start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Back {
    /// To the records whose relation points here.
    Owners(FieldNo),
    /// To where this field of the record itself points.
    Follow(FieldNo),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SortKey {
    pub path: Vec<Step>,
    pub descending: bool,
}

#[derive(Debug)]
pub(crate) struct UniqueDef {
    pub fields: Vec<FieldNo>,
    pub when: Domain,
    pub message: String,
}

#[derive(Debug)]
pub(crate) struct ComputeDef {
    pub model: ModelNo,
    pub fields: Vec<FieldNo>,
    pub run: Run,
    pub stored: bool,
    pub recursive: bool,
    /// The fields that its dependencies cover. Reading another one would leave results out of date.
    pub known: BTreeSet<FieldNo>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Run {
    Function(Batch),
    /// Copies the value at the end of the path of a stored related field.
    Related(FieldNo),
}

#[derive(Debug)]
pub(crate) struct CheckDef {
    pub model: ModelNo,
    pub rule: CheckRule,
}

#[derive(Debug, Clone)]
pub(crate) enum CheckRule {
    Required(Vec<FieldNo>),
    /// The place in `ModelDef::uniques`.
    Unique(usize),
    Company(FieldNo),
    Limit(FieldNo),
    Function(Batch),
}

#[derive(Debug)]
pub(crate) struct HookDef {
    pub model: ModelNo,
    pub run: Batch,
}

impl Registry {
    pub fn has_model(&self, name: &str) -> bool {
        self.names.contains_key(name)
    }

    pub fn model(&self, name: &str) -> Res<&ModelDef> {
        self.names
            .get(name)
            .and_then(|no| self.models.get(no.0))
            .ok_or_else(|| Error::Bug(format!("there is no model {name}")))
    }

    /// Refuses files of modules that would not fit together in this program. See `Judge`.
    pub fn would_fit(&self, files: &[(String, bool)]) -> Res<()> {
        match &self.court.0 {
            Some(judge) => judge(files),
            None => Err(Error::Bug("the program takes no files".to_string())),
        }
    }

    /// What a module offers to scripts under this name.
    pub fn offer(&self, name: &str) -> Option<&Offer> {
        self.offers.get(name)
    }

    /// Whether companies may add something to the documents of this model, see `Builder::take_extras`.
    pub fn takes_extras(&self, model: &str) -> bool {
        self.extras.contains_key(model)
    }

    /// Whether other modules may count for records of this model, see `Builder::take_tallies`.
    pub fn takes_tallies(&self, model: &str) -> bool {
        self.tallies.contains_key(model)
    }

    /// What they count there.
    pub fn tallies(&self, model: &str) -> &[Tally] {
        let place = self.tallies.get(model);
        place.map_or(&[][..], |place| place.tallies.as_slice())
    }

    /// Whether not everybody who may read the record may learn this value of it.
    pub fn is_secret(&self, model: &str, field: &str) -> bool {
        let named = (model.to_string(), field.to_string());
        let has_groups = |def: &FieldDef| def.groups.is_some();
        self.is_secret_model(model)
            || self.secrets.contains(&named)
            || self.field(model, field).is_ok_and(has_groups)
    }

    pub fn is_secret_model(&self, model: &str) -> bool {
        self.secrets.contains(&(model.to_string(), String::new()))
    }

    /// Whether only the kernel itself reads and writes the records, see `ModelBuilder::closed`.
    pub fn is_closed(&self, model: &str) -> bool {
        self.model(model).is_ok_and(|model| model.closed)
    }

    /// Whether people talk with others outside about its records, see `ModelBuilder::talks_for`.
    pub fn talks(&self, model: &str) -> bool {
        self.model(model).is_ok_and(|model| model.talks.is_some())
    }

    pub fn models(&self) -> &[ModelDef] {
        self.models.as_slice()
    }

    pub fn field(&self, model: &str, name: &str) -> Res<&FieldDef> {
        let model = self.model(model)?;
        self.def(self.named(model, name)?)
    }

    /// The fields of a model in the order of their declaration.
    pub fn fields(&self, model: &str) -> Res<Vec<&FieldDef>> {
        let mut found = Vec::new();
        for no in &self.model(model)?.fields {
            found.push(self.def(*no)?);
        }
        Ok(found)
    }

    /// Whether a copy that nobody has changed yet can be saved: it has all that is required, and may be like the original.
    pub fn can_copy(&self, model: &str) -> Res<bool> {
        let model = self.model(model)?;
        for no in &model.fields {
            let def = self.def(*no)?;
            let is_filled = def.copied || def.default.is_some() || def.compute.is_some();
            if def.required && def.writable && !is_filled {
                return Ok(false);
            }
        }
        for unique in &model.uniques {
            let mut is_alike = true;
            for no in &unique.fields {
                let def = self.def(*no)?;
                // Empty texts are never alike.
                let may_be_empty = def.kind.is_text() && !def.required;
                is_alike = is_alike && def.copied && !may_be_empty;
            }
            if is_alike {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub(crate) fn def(&self, no: FieldNo) -> Res<&FieldDef> {
        self.fields
            .get(no.0)
            .ok_or_else(|| Error::Bug(format!("there is no field {}", no.0)))
    }

    pub(crate) fn model_def(&self, no: ModelNo) -> Res<&ModelDef> {
        self.models
            .get(no.0)
            .ok_or_else(|| Error::Bug(format!("there is no model {}", no.0)))
    }

    pub(crate) fn compute_def(&self, no: usize) -> Res<&ComputeDef> {
        self.computes
            .get(no)
            .ok_or_else(|| Error::Bug(format!("there is no computation {no}")))
    }

    pub(crate) fn named(&self, model: &ModelDef, name: &str) -> Res<FieldNo> {
        model
            .names
            .get(name)
            .copied()
            .ok_or_else(|| Error::Bug(format!("{} has no field {name}", model.name)))
    }

    pub(crate) fn target_of(&self, def: &FieldDef) -> Res<ModelNo> {
        def.target
            .ok_or_else(|| Error::Bug(format!("{} is not a relation", self.full_name(def))))
    }

    /// `sale.order.partner_id`, for messages to programmers.
    pub(crate) fn full_name(&self, def: &FieldDef) -> String {
        let model = self
            .models
            .get(def.model.0)
            .map_or("?", |model| model.name.as_str());
        format!("{model}.{}", def.name)
    }

    pub(crate) fn way(&self, model: ModelNo, path: &str) -> Res<Way> {
        let mut way = Way {
            named: Vec::new(),
            steps: Vec::new(),
        };
        let mut here = Some(model);
        for name in path.split('.') {
            // Each x2many on a path multiplies the work of a search.
            if way.named.len() >= MAX_PATH {
                return Err(Error::Bug("the path is too long".to_string()));
            }
            let Some(model) = here else {
                return Err(Error::Bug(format!(
                    "the path {path} goes on after a field that is not a relation"
                )));
            };
            if let Some(last) = way.steps.last_mut() {
                last.guarded = true;
            }
            let no = self.named(self.model_def(model)?, name)?;
            let def = self.def(no)?;
            way.named.push(no);
            if def.is_alias() {
                way.steps.extend(def.path.iter().copied().map(Step::free));
            } else {
                way.steps.push(Step::free(no));
            }
            here = def.target;
        }
        Ok(way)
    }

    /// Only the fields of `way`.
    pub(crate) fn walk(&self, model: ModelNo, path: &str) -> Res<Vec<FieldNo>> {
        let way = self.way(model, path)?;
        Ok(way.steps.iter().map(|step| step.field).collect())
    }
}

impl Step {
    pub fn free(field: FieldNo) -> Step {
        Step {
            field,
            guarded: false,
        }
    }
}

impl FieldDef {
    /// Shows another field and has no value of its own.
    pub(crate) fn is_alias(&self) -> bool {
        !self.path.is_empty() && !self.stored
    }

    /// Whether nobody can make a record without saying what this is.
    pub fn has_to_be_given(&self) -> bool {
        self.required && self.default.is_none() && !self.is_computed()
    }

    pub fn is_computed(&self) -> bool {
        self.compute.is_some()
    }
}

impl ModelDef {
    pub fn action(&self, name: &str) -> Option<&Action> {
        self.actions
            .iter()
            .find(|action| action.name.as_str() == name)
    }

    pub fn has_field(&self, name: &str) -> bool {
        self.names.contains_key(name)
    }
}

//! What screens ask about the declarations when the program starts, so that a wrong name shows up then.

use super::domains::{Place, check};
use super::models::{SortText, sort_keys};
use crate::def::kind::Kind;
use crate::def::registry::{ModelDef, Registry};
use crate::def::rules::Access;
use crate::domain::Domain;
use mbase::{Error, Res};

impl Registry {
    pub fn has_group(&self, code: &str) -> bool {
        self.groups.iter().any(|group| group.code.as_str() == code)
    }

    /// The field that names the records of the model, if there is one.
    pub fn title_of(&self, model: &str) -> Res<Option<&str>> {
        let title = self.model(model)?.title.map(|title| self.def(title));
        Ok(title.transpose()?.map(|title| title.name.as_str()))
    }

    /// Whether a rule lets anybody but the administrator do this with records of the model.
    pub fn is_open_to_people(&self, model: &str, access: Access) -> bool {
        let letter = access.letter();
        self.rules.values().any(|rule| {
            let is_theirs = rule.group.as_deref().is_some_and(|it| it != "base.system");
            is_theirs && rule.model == model && rule.letters.contains(letter)
        })
    }

    /// Whether who may not read a record doesn't learn its name either.
    pub fn has_private_names(&self, model: &str) -> bool {
        self.model(model).is_ok_and(|model| model.private_names)
    }

    /// Whether a condition on records of this model fits its fields.
    pub fn check_condition(&self, model: &str, condition: &Domain) -> Res<()> {
        let model = self.model(model)?.no;
        check(self, Place { model, this: None }, condition)
    }

    /// Whether `Query::order` takes this text.
    pub fn check_order(&self, model: &str, order: &str) -> Res<()> {
        let model = self.model(model)?.no;
        sort_keys(self, SortText { model, text: order }).map(|_| ())
    }

    /// The model of the currencies of an amount.
    pub fn currency_model(&self, model: &str, field: &str) -> Res<&str> {
        let def = self.field(model, field)?;
        match (&def.kind, def.currency.last()) {
            (Kind::Money { .. }, Some(last)) => {
                let target = self.target_of(self.def(*last)?)?;
                Ok(self.model_def(target)?.name.as_str())
            }
            _ => Err(Error::Bug(format!("{model}.{field} is not an amount"))),
        }
    }

    /// The path to the currency of the amount at a path: `order_id.currency_id` for `order_id.total`, and also for a field
    /// that is related to it. `None` if there is no amount.
    pub fn currency_path(&self, model: &str, path: &str) -> Res<Option<String>> {
        let named = self.way(self.model(model)?.no, path)?.named;
        let last = named
            .last()
            .ok_or_else(|| Error::Bug("empty path".to_string()))?;
        let def = self.def(*last)?;
        if !matches!(def.kind, Kind::Money { .. }) {
            return Ok(None);
        }
        let mut names = Vec::new();
        names.extend(path.rsplit_once('.').map(|(way, _)| way));
        for step in &def.currency {
            names.push(self.def(*step)?.name.as_str());
        }
        Ok(Some(names.join(".")))
    }
}

impl ModelDef {
    /// The paths that `Tx::suggest` looks in.
    pub fn search_by(&self) -> &[String] {
        self.search_by.as_slice()
    }

    /// The default order as it was declared, or `id`.
    pub fn order(&self) -> &str {
        self.order_text.as_str()
    }
}

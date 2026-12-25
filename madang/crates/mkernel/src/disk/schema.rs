//! What the rows in the files mean. It goes by names, so the program may gain models and fields.

use crate::def::registry::Registry;
use crate::store::code::{Reader, put_len, put_text};
use mbase::Res;

#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Schema {
    pub models: Vec<StoredModel>,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct StoredModel {
    pub name: String,
    /// `(name, what is stored)` in the order of a row.
    pub fields: Vec<(String, String)>,
}

impl Schema {
    pub fn of(reg: &Registry) -> Res<Schema> {
        let mut models = Vec::new();
        for model in &reg.models {
            let mut fields = Vec::new();
            for field in &model.slots {
                let def = reg.def(*field)?;
                fields.push((def.name.clone(), def.kind.storage()));
            }
            models.push(StoredModel {
                name: model.name.clone(),
                fields,
            });
        }
        Ok(Schema { models })
    }

    pub fn put(&self, out: &mut Vec<u8>) {
        put_len(out, self.models.len());
        for model in &self.models {
            put_text(out, &model.name);
            put_len(out, model.fields.len());
            for (name, stored) in &model.fields {
                put_text(out, name);
                put_text(out, stored);
            }
        }
    }

    pub fn read(reader: &mut Reader) -> Res<Schema> {
        let mut models = Vec::new();
        for _ in 0..reader.len()? {
            let name = reader.text()?;
            let mut fields = Vec::new();
            for _ in 0..reader.len()? {
                fields.push((reader.text()?, reader.text()?));
            }
            models.push(StoredModel { name, fields });
        }
        Ok(Schema { models })
    }
}

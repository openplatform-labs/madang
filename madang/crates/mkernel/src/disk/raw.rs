use super::schema::{Schema, StoredModel};
use super::wal::{Change, Commit};
use crate::def::registry::{FieldNo, ModelNo, Registry};
use crate::store::{Row, Rows, Seen, Store};
use crate::value::Value;
use mbase::{Error, Res};

/// The records as the files have them, by the models of the files.
#[derive(Default)]
pub(super) struct Raw {
    pub schema: Schema,
    pub tables: Vec<RawTable>,
    pub commits: i64,
}

#[derive(Default)]
pub(super) struct RawTable {
    pub rows: Rows,
    pub next_id: i64,
}

impl Raw {
    pub fn replay(&mut self, commit: Commit) -> Res<()> {
        for change in commit.changes {
            let (Change::Put { model, .. }
            | Change::Remove { model, .. }
            | Change::Next { model, .. }) = &change;
            let table = self
                .tables
                .get_mut(model.0)
                .ok_or_else(|| Error::Storage("없는 표의 기록이 있습니다.".to_string()))?;
            match change {
                Change::Put { id, row, .. } => table.rows.insert(id, row)?,
                Change::Remove { id, .. } => {
                    table.rows.remove(id);
                }
                Change::Next { next_id, .. } => table.next_id = next_id,
            }
        }
        self.commits = commit.seq;
        Ok(())
    }

    /// Moves the records to the models of the program. Fields that it doesn't have any more must be empty, since the
    /// next snapshot would drop their values.
    pub fn into_store(self, reg: &Registry) -> Res<(Store, Vec<FieldNo>)> {
        let mut store = Store::new(reg)?;
        store.commits = self.commits;
        let mut added = Vec::new();
        for (model, table) in self.schema.models.iter().zip(self.tables) {
            let Some(no) = reg.names.get(&model.name).copied() else {
                if table.rows.len() == 0 {
                    continue;
                }
                return Err(Error::Storage(format!(
                    "저장된 모델 {}이(가) 프로그램에 없습니다. 이 모델의 모듈을 다시 넣고 시작하십시오.",
                    model.name
                )));
            };
            let plan = Layout::between(reg, no, model)?;
            let target = store.table_mut(no)?;
            target.next_id = table.next_id.max(1);
            target.rows = if plan.keeps_all {
                table.rows
            } else {
                let mut rows = Rows::default();
                for (id, row) in table.rows.iter() {
                    rows.insert(id, plan.convert(model, row)?)?;
                }
                rows
            };
            target.index_all()?;
            added.extend(plan.added);
        }
        Ok((store, added))
    }
}

/// Where a value of the file goes.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    Slot(usize),
    /// It is computed when somebody reads it now.
    Computed,
    Gone,
}

struct Layout {
    /// By the place in the file.
    places: Vec<Place>,
    empty: Vec<Value>,
    added: Vec<FieldNo>,
    /// Whether the rows can stay as they are.
    keeps_all: bool,
}

impl Layout {
    fn between(reg: &Registry, no: ModelNo, model: &StoredModel) -> Res<Layout> {
        let def = reg.model_def(no)?;
        let mut empty = Vec::new();
        let mut added = Vec::new();
        for field in &def.slots {
            let def = reg.def(*field)?;
            empty.push(def.kind.empty());
            if !model.fields.iter().any(|(name, _)| *name == def.name) {
                added.push(*field);
            }
        }
        let mut places = Vec::new();
        for (name, stored) in &model.fields {
            let known = def
                .names
                .get(name)
                .map(|field| reg.def(*field))
                .transpose()?;
            let Some(def) = known else {
                places.push(Place::Gone);
                continue;
            };
            let Some(slot) = def.slot else {
                places.push(Place::Computed);
                continue;
            };
            if def.kind.storage() != *stored {
                return Err(Error::Storage(format!(
                    "{}의 저장 형식이 {stored}에서 {}(으)로 바뀌었습니다. 새 이름의 필드를 쓰십시오.",
                    reg.full_name(def),
                    def.kind.storage()
                )));
            }
            places.push(Place::Slot(slot));
        }
        let mut own_places = places.iter().enumerate();
        let keeps_all = places.len() == empty.len()
            && own_places.all(|(own, place)| *place == Place::Slot(own));
        Ok(Layout {
            keeps_all,
            places,
            empty,
            added,
        })
    }

    fn convert(&self, model: &StoredModel, row: &Row) -> Res<Row> {
        let mut new = self.empty.clone();
        for (place, value) in row.cells().enumerate() {
            match self.places.get(place).copied().unwrap_or(Place::Gone) {
                Place::Slot(slot) => {
                    if let Some(cell) = new.get_mut(slot) {
                        *cell = value.value();
                    }
                }
                Place::Computed => {}
                Place::Gone if is_blank(value) => {}
                Place::Gone => {
                    let name = model
                        .fields
                        .get(place)
                        .map_or("?", |(name, _)| name.as_str());
                    return Err(Error::Storage(format!(
                        "저장된 필드 {}.{name}이(가) 프로그램에 없는데 값이 남아 있습니다.",
                        model.name
                    )));
                }
            }
        }
        Row::new(&new)
    }
}

fn is_blank(value: Seen) -> bool {
    match value {
        Seen::Bool(value) => !value,
        Seen::Int(value) => value == 0,
        Seen::Dec(value) => value.is_zero(),
        value => value.is_empty(),
    }
}

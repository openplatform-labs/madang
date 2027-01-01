use super::change::no_record;
use super::{Mode, Tx};
use crate::def::field::OnDelete;
use crate::def::kind::Kind;
use crate::def::registry::{FieldNo, ModelDef, ModelNo};
use crate::def::rules::Access;
use crate::store::Seen;
use crate::value::Value;
use mbase::{Error, Res};
use std::collections::{BTreeMap, BTreeSet};

/// How often guards may add to what is deleted.
const MAX_ROUNDS: usize = 16;

/// All that goes together, and the links to it from records that stay.
#[derive(Debug, Default)]
struct Closure {
    gone: BTreeMap<ModelNo, BTreeSet<i64>>,
    links: Vec<(FieldNo, i64)>,
}

/// A record that keeps another one from being deleted.
#[derive(Debug, Clone, Copy)]
struct Hold {
    link: FieldNo,
    owner: i64,
    held: (ModelNo, i64),
}

impl Closure {
    fn has(&self, model: ModelNo, id: i64) -> bool {
        self.gone.get(&model).is_some_and(|ids| ids.contains(&id))
    }
}

impl<'a> Tx<'a> {
    /// Deletes records and all that can't live without them.
    pub fn delete(&mut self, model: &str, ids: &[i64]) -> Res<()> {
        let model = self.reg.model(model)?;
        self.op(|tx| tx.delete_in(model, ids))
    }

    /// The user needs the right to the records themselves. What goes with them is part of them.
    pub(super) fn delete_in(&mut self, model: &'a ModelDef, ids: &[i64]) -> Res<()> {
        for id in ids {
            if !self.has_row(model.no, *id)? {
                return Err(no_record(model, *id));
            }
        }
        self.check_records(model.no, ids, Access::Delete)?;
        let mut guarded: BTreeMap<ModelNo, BTreeSet<i64>> = BTreeMap::new();
        for _ in 0..MAX_ROUNDS {
            let closure = self.closure(model, ids)?;
            let mut open = Vec::new();
            for (model, ids) in &closure.gone {
                let seen = guarded.entry(*model).or_default();
                let new: Vec<i64> = ids.iter().copied().filter(|id| seen.insert(*id)).collect();
                if !new.is_empty() {
                    open.push((*model, new));
                }
            }
            if open.is_empty() || self.mode == Mode::Draft {
                return self.remove(closure);
            }
            // A guard may take something off or delete something itself, so everything is looked up again.
            for (model, ids) in open {
                self.run_guards(model, &ids)?;
            }
        }
        Err(Error::Bug(
            "the guards against deletion do not settle".to_string(),
        ))
    }

    fn run_guards(&mut self, model: ModelNo, ids: &[i64]) -> Res<()> {
        for guard in &self.reg.model_def(model)?.on_delete {
            let ids = self.existing(model, ids.iter().copied().collect())?;
            if !ids.is_empty() {
                self.sudo(|tx| guard(tx, &ids))?;
            }
        }
        Ok(())
    }

    fn closure(&mut self, model: &ModelDef, ids: &[i64]) -> Res<Closure> {
        let mut closure = Closure::default();
        let mut restricted = Vec::new();
        let mut open: Vec<(ModelNo, i64)> = ids.iter().map(|id| (model.no, *id)).collect();
        while let Some((model, id)) = open.pop() {
            if !self.has_row(model, id)? || !closure.gone.entry(model).or_default().insert(id) {
                continue;
            }
            for field in &self.reg.model_def(model)?.incoming {
                let def = self.reg.def(*field)?;
                self.ensure_due(def)?;
                let Some(slot) = def.slot else {
                    continue;
                };
                for owner in self.store.table(def.model)?.owners(slot, id) {
                    match (&def.kind, def.on_delete) {
                        (Kind::One { .. }, OnDelete::Cascade) => open.push((def.model, owner)),
                        (Kind::One { .. }, OnDelete::Restrict) => {
                            restricted.push(Hold {
                                link: *field,
                                owner,
                                held: (model, id),
                            });
                        }
                        _ => closure.links.push((*field, owner)),
                    }
                }
            }
        }
        let mut holds = Vec::new();
        for hold in restricted {
            if !closure.has(self.reg.def(hold.link)?.model, hold.owner) {
                holds.push(hold);
            }
        }
        match holds.first() {
            Some(first) => Err(self.refuse_held(&holds, first)?),
            None => Ok(closure),
        }
    }

    /// Names a record that holds on to another, if the user may know one of them.
    fn refuse_held(&mut self, holds: &[Hold], first: &Hold) -> Res<Error> {
        for hold in holds {
            let link = self.reg.def(hold.link)?;
            let (model, id) = hold.held;
            let is_known = self.as_person(|tx| {
                Ok(tx.may_read(link.model, hold.owner)?
                    && tx.may_read(model, id)?
                    && tx.check_field(link).is_ok())
            })?;
            if is_known {
                return Ok(Error::Invalid(format!(
                    "'{}'은(는) {} '{}'의 '{}'에서 쓰고 있어 삭제할 수 없습니다.",
                    self.title(model, id)?,
                    self.reg.model_def(link.model)?.label,
                    self.title(link.model, hold.owner)?,
                    link.label
                )));
            }
        }
        let (model, id) = first.held;
        let what = if self.as_person(|tx| tx.may_read(model, id))? {
            format!("'{}'은(는) ", self.title(model, id)?)
        } else {
            String::new()
        };
        Ok(Error::Invalid(format!(
            "{what}다른 문서에서 쓰고 있어 삭제할 수 없습니다."
        )))
    }

    fn remove(&mut self, closure: Closure) -> Res<()> {
        self.refuse_needed(&closure)?;
        for (field, owner) in &closure.links {
            let def = self.reg.def(*field)?;
            if closure.has(def.model, *owner) {
                continue;
            }
            let value = match self.ready(def, *owner)? {
                Seen::Refs(ids) => {
                    let target = self.reg.target_of(def)?;
                    let stay = ids
                        .to_vec()
                        .into_iter()
                        .filter(|id| !closure.has(target, *id));
                    Value::Refs(stay.collect())
                }
                _ => Value::Null,
            };
            self.put(def, *owner, value)?;
        }
        // The way from a record to what depends on it goes through its own links, so it is walked before they go.
        for (model, ids) in &closure.gone {
            let ids: Vec<i64> = ids.iter().copied().collect();
            self.follow_triggers(&self.reg.model_def(*model)?.arrivals, &ids)?;
        }
        for (model, ids) in &closure.gone {
            let model = self.reg.model_def(*model)?;
            for id in ids {
                self.drop_row(model, *id)?;
            }
            if model.logged {
                self.drop_history(model, ids)?;
            }
            self.drop_activities(model, ids)?;
            self.drop_followers(model, ids)?;
            self.drop_notices(model, ids)?;
            self.drop_drafts(model, ids)?;
            self.drop_extras(model, ids)?;
            if model.talks.is_some() {
                self.drop_messages(model, ids)?;
            }
        }
        Ok(())
    }

    /// Records that the program itself refers to, and users who appear as the author of something.
    fn refuse_needed(&mut self, closure: &Closure) -> Res<()> {
        for (model, ids) in &closure.gone {
            let model = self.reg.model_def(*model)?;
            for id in ids {
                if self.is_seeded(model, *id)? {
                    let title = self.heard_title(model.no, *id)?;
                    return Err(Error::Invalid(format!(
                        "'{title}'은(는) 프로그램이 쓰는 기본 자료라서 삭제할 수 없습니다."
                    )));
                }
            }
            if model.name == "res.users" {
                self.refuse_authors(closure, ids)?;
            }
        }
        Ok(())
    }

    fn refuse_authors(&mut self, closure: &Closure, users: &BTreeSet<i64>) -> Res<()> {
        for model in &self.reg.models {
            for name in ["create_uid", "write_uid"] {
                let Some(slot) = self.reg.def(self.reg.named(model, name)?)?.slot else {
                    continue;
                };
                for (id, row) in self.store.table(model.no)?.rows.iter() {
                    let author = row.get(slot).and_then(|value| value.as_ref_id());
                    if author.is_some_and(|it| users.contains(&it)) && !closure.has(model.no, id) {
                        return Err(Error::Invalid(
                            "이 사용자가 만들거나 고친 자료가 있어 삭제할 수 없습니다. 대신 사용을 중지하십시오."
                                .to_string(),
                        ));
                    }
                }
            }
        }
        Ok(())
    }
}

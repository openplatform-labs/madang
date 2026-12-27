use super::Tx;
use super::compile::This;
use super::plan::Plan;
use super::scan::{Guards, Quick};
use crate::build::{SortText, sort_keys, sort_names};
use crate::def::registry::{ModelDef, ModelNo};
use crate::def::rules::Access;
use crate::domain::{Domain, field};
use crate::vals::Vals;
use mbase::{Error, Res};
use std::sync::Arc;

/// A page of a search. Start from `Query::new` and change what differs.
#[derive(Debug, Clone, PartialEq)]
pub struct Query {
    pub domain: Domain,
    /// As in `ModelBuilder::order`. Empty for the order of the model.
    pub order: String,
    pub offset: usize,
    pub limit: Option<usize>,
    /// Archived records too. A condition on `active` does the same.
    pub archived: bool,
}

impl Query {
    pub fn new(domain: Domain) -> Query {
        Query {
            domain,
            order: String::new(),
            offset: 0,
            limit: None,
            archived: false,
        }
    }

    pub fn order(mut self, order: &str) -> Query {
        self.order = order.to_string();
        self
    }

    pub fn page(mut self, offset: usize, limit: usize) -> Query {
        self.offset = offset;
        self.limit = Some(limit);
        self
    }

    pub fn archived(mut self) -> Query {
        self.archived = true;
        self
    }
}

/// The last search of a transaction. A page, its count, its totals and its groups all ask for the same.
/// What the user may read is a part of the plan.
pub(super) struct Found {
    model: ModelNo,
    plan: Plan,
    ids: Arc<Vec<i64>>,
}

/// Searches give only what the user may read. Archived records (`active` is false) are left out unless the condition
/// itself is on `active`.
impl Tx<'_> {
    /// All matches in the order of the model.
    pub fn search(&mut self, model: &str, domain: Domain) -> Res<Vec<i64>> {
        self.page(model, &Query::new(domain))
    }

    /// The first match.
    pub fn find(&mut self, model: &str, domain: Domain) -> Res<Option<i64>> {
        let found = self.page(model, &Query::new(domain).page(0, 1))?;
        Ok(found.first().copied())
    }

    pub fn page(&mut self, model: &str, query: &Query) -> Res<Vec<i64>> {
        let model = self.reg.model(model)?;
        let found = self.matches_of(model, &query.domain, query.archived)?;
        let end = match query.limit {
            Some(limit) => query.offset.saturating_add(limit),
            None => usize::MAX,
        };
        let part = query.offset..end;
        if query.order.is_empty() {
            return self.sort(model.no, &model.order, &found, part);
        }
        let text = SortText {
            model: model.no,
            text: &query.order,
        };
        for field in sort_names(self.reg, text)? {
            self.check_field(self.reg.def(field)?)?;
        }
        let keys = sort_keys(self.reg, text)?;
        self.sort(model.no, &keys, &found, part)
    }

    pub fn count(&mut self, model: &str, domain: Domain) -> Res<usize> {
        let model = self.reg.model(model)?;
        Ok(self.matches_of(model, &domain, false)?.len())
    }

    /// Whether a record meets a condition, archived or not.
    pub fn matches(&mut self, model: &str, id: i64, domain: &Domain) -> Res<bool> {
        let model = self.reg.model(model)?;
        self.check_records(model.no, &[id], Access::Read)?;
        let plan = self.compile(model.no, domain, This::None)?;
        self.prepare(&plan)?;
        self.meets(&plan, id)
    }

    /// Records whose `search_by` fields contain the text, as `(id, label)`, or else each of its words. For pickers and the
    /// command line.
    pub fn suggest(
        &mut self,
        model: &str,
        text: &str,
        domain: Domain,
        limit: usize,
    ) -> Res<Vec<(i64, String)>> {
        let known = self.reg.model(model)?;
        let mut found = Vec::new();
        for words in readings(text) {
            let wanted = self.by_text(known, &words).and(domain.clone());
            found = self.page(model, &Query::new(wanted).page(0, limit))?;
            if !found.is_empty() {
                break;
            }
        }
        self.with_titles(known.no, found)
    }

    /// The records that a relation may choose, given what is on the form (`Field::limit_to` with `this`).
    pub fn pick(
        &mut self,
        model: &str,
        relation: &str,
        form: &Vals,
        text: &str,
        limit: usize,
    ) -> Res<Vec<(i64, String)>> {
        let def = self.reg.field(model, relation)?;
        self.check_field(def)?;
        let target = self.reg.model_def(self.reg.target_of(def)?)?;
        let allowed = match &def.limit {
            Some(domain) => {
                let this = This::Form(self.reg.model(model)?.no, form);
                Some(self.sudo(|tx| tx.compile(target.no, domain, this))?)
            }
            None => None,
        };
        let archived = def.limit.as_ref().is_some_and(|it| it.mentions("active"));
        let mut found = Vec::new();
        for words in readings(text) {
            let wanted = self.by_text(target, &words);
            let mut plan = self.compile(target.no, &wanted, This::None)?;
            if let Some(allowed) = &allowed {
                plan = Plan::every(vec![plan, allowed.clone()]);
            }
            let matches = self.select(target, plan, archived)?;
            found = self.sort(target.no, &target.order, &matches, 0..limit)?;
            if !found.is_empty() {
                break;
            }
        }
        self.with_titles(target.no, found)
    }

    fn with_titles(&mut self, model: ModelNo, ids: Vec<i64>) -> Res<Vec<(i64, String)>> {
        let mut named = Vec::new();
        for id in ids {
            named.push((id, self.title(model, id)?));
        }
        Ok(named)
    }

    /// The readable matches in the order of their ids.
    pub(super) fn matches_of(
        &mut self,
        model: &ModelDef,
        domain: &Domain,
        archived: bool,
    ) -> Res<Arc<Vec<i64>>> {
        let plan = self.compile(model.no, domain, This::None)?;
        self.select(model, plan, archived || domain.mentions("active"))
    }

    fn select(&mut self, model: &ModelDef, plan: Plan, archived: bool) -> Res<Arc<Vec<i64>>> {
        let mut parts = Vec::new();
        if !self.sudo {
            if !self.may_no(model.no, Access::Read)? {
                return Err(self.no_access(model, Access::Read));
            }
            parts.push((*self.access_plan(model.no, Access::Read)?).clone());
        }
        if model.active.is_some() && !archived {
            let domain = field("active").eq(true);
            parts.push(self.compile(model.no, &domain, This::None)?);
        }
        parts.push(plan);
        let plan = Plan::every(parts);
        self.prepare(&plan)?;
        let guards = self.make_ready(&plan.steps())?;
        if let Some(last) = &self.last_found
            && last.model == model.no
            && last.plan == plan
        {
            return Ok(Arc::clone(&last.ids));
        }
        let ids = Arc::new(self.look_through(model.no, &plan, &guards)?);
        self.last_found = Some(Found {
            model: model.no,
            plan,
            ids: Arc::clone(&ids),
        });
        Ok(ids)
    }

    fn look_through(&mut self, model: ModelNo, plan: &Plan, guards: &Guards) -> Res<Vec<i64>> {
        let parts = match plan {
            Plan::Every(parts) => parts.as_slice(),
            _ => std::slice::from_ref(plan),
        };
        let table = self.store.table(model)?;
        let candidates = self.few_candidates(plan, table.rows.len())?;
        let count = candidates.as_ref().map_or(table.rows.len(), Vec::len);
        if self.most_rows.is_some_and(|most| count > most) {
            return Err(Error::Invalid(
                "찾을 것이 너무 많습니다. 모듈의 찾는 조건을 좁혀야 합니다.".to_string(),
            ));
        }
        let sight = self.sight(guards, count);
        let mut quick = Vec::new();
        let mut slow = Vec::new();
        for part in parts {
            match sight.quick(part)? {
                Some(part) => quick.push(part),
                None => slow.push(part),
            }
        }
        let mut quick = Quick::Every(quick);
        let mut found = Vec::new();
        match candidates {
            Some(ids) => {
                for (id, row) in table.rows_of(&ids) {
                    if quick.holds(id, row) {
                        found.push(id);
                    }
                }
            }
            None => {
                for (id, row) in table.rows.iter() {
                    if quick.holds(id, row) {
                        found.push(id);
                    }
                }
            }
        }
        for part in slow {
            // One computation for all is quicker than one for each.
            if let Plan::Test { path, .. } = part
                && let [only] = path.as_slice()
            {
                self.ensure(self.reg.def(only.field)?, &found)?;
            }
            let mut kept = Vec::new();
            for id in found {
                if self.meets(part, id)? {
                    kept.push(id);
                }
            }
            found = kept;
        }
        Ok(found)
    }
}

impl Tx<'_> {
    /// Each of these is in one of the fields. Leaves out the fields that the user can't see, so that the others can still be
    /// searched.
    fn by_text(&mut self, model: &ModelDef, words: &[&str]) -> Domain {
        let mut whole = Domain::All;
        for word in words {
            let mut parts = Vec::new();
            for path in &model.search_by {
                if self.visible_steps(model.no, path).is_ok() {
                    parts.push(field(path).contains(word));
                }
            }
            whole = whole.and(Domain::Or(parts));
        }
        whole
    }

    pub(super) fn no_access(&self, model: &ModelDef, access: Access) -> Error {
        Error::Access(format!(
            "{} 레코드를 {} 권한이 없습니다.",
            model.label,
            access.verb()
        ))
    }
}

/// A text as it stands, and then word by word: a name on the screen may be made of several fields, such as code and name.
fn readings(text: &str) -> Vec<Vec<&str>> {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() < 2 {
        return vec![words];
    }
    vec![vec![text], words]
}

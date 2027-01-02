//! Who may do what. Allowed is what a rule of one of the user's groups grants and no rule without a group forbids.

use super::compile::This;
use super::plan::Plan;
use super::{Channel, Tx};
use crate::def::registry::{FieldDef, ModelDef, ModelNo};
use crate::def::rules::Access;
use crate::domain::{Domain, field};
use crate::system::{ADMINS, EVERYBODY};
use mbase::{Error, Res};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// What was found out already in this transaction.
#[derive(Default)]
pub(super) struct Known {
    pub plans: BTreeMap<(ModelNo, Access), Arc<Plan>>,
    pub records: BTreeSet<(ModelNo, i64)>,
    /// The models whose rules are being worked out.
    open: Vec<ModelNo>,
}

impl Tx<'_> {
    /// Whether the user may do this to some records of the model at least.
    pub fn may(&mut self, model: &str, access: Access) -> Res<bool> {
        self.may_no(self.reg.model(model)?.no, access)
    }

    /// Whether the user may do this to this record.
    pub fn may_record(&mut self, model: &str, id: i64, access: Access) -> Res<bool> {
        let model = self.reg.model(model)?.no;
        if self.sudo {
            return Ok(true);
        }
        let plan = self.access_plan(model, access)?;
        Ok(self.has_row(model, id)? && self.meets(&plan, id)?)
    }

    /// Whether the user is in a group that may see every field on this path. A screen leaves out the others, since reading
    /// one is an error.
    pub fn may_see(&mut self, model: &str, path: &str) -> Res<bool> {
        let model = self.reg.model(model)?.no;
        match self.visible_steps(model, path) {
            Ok(_) => Ok(true),
            Err(Error::Access(_)) => Ok(false),
            Err(error) => Err(error),
        }
    }

    pub(super) fn may_read(&mut self, model: ModelNo, id: i64) -> Res<bool> {
        if self.sudo || self.access.records.contains(&(model, id)) {
            return Ok(true);
        }
        let plan = self.access_plan(model, Access::Read)?;
        let can = self.has_row(model, id)? && self.meets(&plan, id)?;
        if can {
            self.access.records.insert((model, id));
        }
        Ok(can)
    }

    /// Whether the user is in the group, directly or through another group, and the group counts where the user has
    /// logged in.
    pub fn has_group(&mut self, code: &str) -> Res<bool> {
        Ok(self.my_groups()?.values().any(|mine| mine == code))
    }

    /// Whether this user may enter the administration, wherever the current one has logged in.
    pub fn is_admin(&mut self, uid: i64) -> Res<bool> {
        Ok(self.groups_of(uid)?.values().any(|code| code == ADMINS))
    }

    /// The groups that count now, by their ids. Every right is decided by these: a group that the channel leaves out gives
    /// nothing, whatever a screen or a message says. It goes last, since another group may imply it.
    fn my_groups(&mut self) -> Res<BTreeMap<i64, String>> {
        let mut groups = self.groups_of(self.uid)?;
        match self.channel {
            None => {}
            Some(Channel::Office) => groups.retain(|_, code| code != ADMINS),
            Some(Channel::Admin) => groups.retain(|_, code| code == ADMINS || code == EVERYBODY),
            Some(Channel::Customer) => groups.clear(),
        }
        Ok(groups)
    }

    /// The groups of a user with all that they imply.
    fn groups_of(&mut self, uid: i64) -> Res<BTreeMap<i64, String>> {
        let users = self.reg.model("res.users")?;
        let direct = self.reg.def(self.reg.named(users, "group_ids")?)?;
        let implied = self.reg.field("res.groups", "implied_ids")?;
        let code = self.reg.field("res.groups", "code")?;
        let mut found = BTreeMap::new();
        if !self.has_row(users.no, uid)? {
            return Ok(found);
        }
        let mut open = self.ready(direct, uid)?.ids();
        while let Some(group) = open.pop() {
            if found.contains_key(&group) {
                continue;
            }
            let code = self.ready(code, group)?.text().to_string();
            found.insert(group, code);
            open.extend(self.ready(implied, group)?.ids());
        }
        Ok(found)
    }

    pub(super) fn may_no(&mut self, model: ModelNo, access: Access) -> Res<bool> {
        if self.sudo {
            return Ok(true);
        }
        Ok(!matches!(
            *self.access_plan(model, access)?,
            Plan::Always(false)
        ))
    }

    /// The user may do this to all of these records.
    pub(super) fn check_records(&mut self, model: ModelNo, ids: &[i64], access: Access) -> Res<()> {
        if self.sudo {
            return Ok(());
        }
        let plan = self.access_plan(model, access)?;
        let def = self.reg.model_def(model)?;
        match *plan {
            Plan::Always(true) => return Ok(()),
            Plan::Always(false) => return Err(self.no_access(def, access)),
            _ => {}
        }
        for id in ids {
            let known = access == Access::Read && self.access.records.contains(&(model, *id));
            if known {
                continue;
            }
            if !self.has_row(model, *id)? {
                return Err(super::change::no_record(def, *id));
            }
            if !self.meets(&plan, *id)? {
                return Err(self.no_access(def, access));
            }
            if access == Access::Read {
                self.access.records.insert((model, *id));
            }
        }
        Ok(())
    }

    pub(super) fn check_field(&mut self, def: &FieldDef) -> Res<()> {
        let Some(groups) = def.groups.as_ref().filter(|_| !self.sudo) else {
            return Ok(());
        };
        let mine = self.my_groups()?;
        if groups
            .iter()
            .any(|group| mine.values().any(|code| code == group))
        {
            return Ok(());
        }
        Err(Error::Access(format!(
            "'{}' 항목을 볼 권한이 없습니다.",
            def.label
        )))
    }

    /// Which records the user may do this to.
    pub(super) fn access_plan(&mut self, model: ModelNo, access: Access) -> Res<Arc<Plan>> {
        if let Some(plan) = self.access.plans.get(&(model, access)) {
            return Ok(Arc::clone(plan));
        }
        let def = self.reg.model_def(model)?;
        // `build` refuses such rules.
        if self.access.open.contains(&model) {
            return Err(Error::Bug(format!(
                "the access rules of {} lead back to it",
                def.name
            )));
        }
        self.access.open.push(model);
        // The rules themselves are read without rules.
        let plan = self.sudo(|tx| tx.build_access(def, access));
        self.access.open.pop();
        let plan = Arc::new(plan?);
        self.access.plans.insert((model, access), Arc::clone(&plan));
        Ok(plan)
    }

    fn build_access(&mut self, model: &ModelDef, access: Access) -> Res<Plan> {
        if model.closed {
            return Ok(Plan::Always(false));
        }
        let groups = self.my_groups()?;
        let mut granted = Vec::new();
        let mut limits = Vec::new();
        for (group, domain) in self.rules_of(model, access)? {
            match group {
                Some(group) if groups.contains_key(&group) => granted.push(domain),
                Some(_) => {}
                None => limits.push(domain),
            }
        }
        // A record that extends another one also needs the right to that one.
        for link in &model.delegates {
            limits.push(field(&self.reg.def(*link)?.name).allows(access));
        }
        limits.push(Domain::Or(granted));
        self.compile(model.no, &Domain::And(limits), This::None)
    }

    /// The active rules for a model as `(group, condition)`.
    fn rules_of(&mut self, model: &ModelDef, access: Access) -> Res<Vec<(Option<i64>, Domain)>> {
        let rules = self.reg.model("ir.access")?;
        let covered = field("model")
            .eq(model.name.as_str())
            .and(field(access.column()).eq(true));
        let mut found = Vec::new();
        for rule in self.matches_of(rules, &covered, false)?.iter().copied() {
            let group = self.link("ir.access", rule, "group_id")?;
            let key = self.text("ir.access", rule, "key")?;
            let domain = match self.reg.rules.get(&key) {
                Some(rule) => rule.domain.clone(),
                // Without its condition a declared rule must not become an unlimited one.
                None if self.flag("ir.access", rule, "declared")? => Domain::Nothing,
                None => Domain::All,
            };
            found.push((group, domain));
        }
        Ok(found)
    }
}

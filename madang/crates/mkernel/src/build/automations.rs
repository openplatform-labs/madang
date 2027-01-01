//! Whether rules can work with what a module names for them, see `Automation`.

use super::Linker;
use crate::def::automation::Automation;
use crate::def::kind::Kind;
use crate::def::registry::{FieldDef, ModelNo};
use mbase::{Error, Res};

const USERS: &str = "res.users";

impl Linker {
    pub(super) fn check_automations(&mut self) {
        for automation in self.reg.automations.clone() {
            let result = self.check_automation(&automation);
            self.keep(&automation.rules, result);
        }
    }

    fn check_automation(&self, automation: &Automation) -> Res<()> {
        let watched = self.reg.model(&automation.model)?;
        if !watched.logged || watched.closed {
            return wrong(format!("{}: 이력을 남기는 모델이 아닙니다.", watched.name));
        }
        let scope = self.reg.field(&watched.name, &automation.scope)?;
        let scope_id = self.reg.field(&automation.rules, Automation::SCOPE)?;
        if !is_link(scope) || scope.target != scope_id.target {
            return wrong(format!("{}: 규칙의 scope_id와 다릅니다.", scope.name));
        }
        let rules = self.reg.model(&automation.rules)?;
        let has = |name: &str| match rules.has_field(name) {
            true => Ok(()),
            false => wrong(format!("{name}: 규칙에 없는 필드입니다.")),
        };
        for name in Automation::FIELDS {
            has(name)?;
        }
        for name in &automation.watches {
            let field = self.reg.field(&watched.name, name)?;
            seen_by_all(field)?;
            if !field.tracked {
                return wrong(format!("{name}: 이력에 남는(tracked) 필드가 아닙니다."));
            }
            match field.kind {
                Kind::Choice(_) => has(&Automation::value_field(name))?,
                Kind::One { .. } => {}
                _ => return wrong(format!("{name}: 고르기나 연결만 살필 수 있습니다.")),
            }
        }
        for path in &automation.people {
            let steps = self.reg.walk(watched.no, path)?;
            let users: Option<ModelNo> = self.reg.names.get(USERS).copied();
            for step in &steps {
                let step = self.reg.def(*step)?;
                seen_by_all(step)?;
                if !is_link(step) {
                    return wrong(format!("{path}: 한 사람에게 가지 않습니다."));
                }
            }
            let last = steps.last().map(|step| self.reg.def(*step)).transpose()?;
            if last.is_none_or(|last| last.target != users) {
                return wrong(format!("{path}: 사용자에게 가지 않습니다."));
            }
            has(&Automation::person_field(path))?;
        }
        Ok(())
    }
}

/// What a rule does is told to everybody who reads the record, and would tell what is in there.
fn seen_by_all(field: &FieldDef) -> Res<()> {
    match field.groups {
        Some(_) => wrong(format!(
            "{}: 볼 수 있는 그룹을 정한 필드라 자동화에 쓸 수 없습니다.",
            field.name
        )),
        None => Ok(()),
    }
}

fn is_link(field: &FieldDef) -> bool {
    matches!(field.kind, Kind::One { .. })
}

fn wrong<T>(text: String) -> Res<T> {
    Err(Error::Bug(text))
}

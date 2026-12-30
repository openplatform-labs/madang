use super::Linker;
use crate::def::kind::Kind;
use crate::def::registry::{FieldDef, FieldNo, ModelNo};
use mbase::{Error, Res};

impl Linker {
    /// Finds what relations, related fields and amounts refer to.
    pub(super) fn link_relations(&mut self) {
        for no in self.field_numbers() {
            self.link(no, |linker, def| linker.link_target(no, def));
        }
        for no in self.field_numbers() {
            self.link(no, |linker, _| linker.link_related(no, &mut Vec::new()));
        }
        for no in self.field_numbers() {
            self.link(no, |linker, def| linker.link_currency(no, def));
        }
    }

    fn link<F: FnOnce(&mut Linker, &FieldDef) -> Res<()>>(&mut self, no: FieldNo, work: F) {
        let Ok(def) = self.reg.def(no).cloned() else {
            return;
        };
        let place = self.reg.full_name(&def);
        let result = work(self, &def);
        self.keep(&place, result);
    }

    fn model_named(&self, name: &str) -> Res<ModelNo> {
        self.reg
            .names
            .get(name)
            .copied()
            .ok_or_else(|| Error::Bug(format!("{name} 모델이 없습니다.")))
    }

    fn link_target(&mut self, no: FieldNo, def: &FieldDef) -> Res<()> {
        let (to, inverse) = match &def.kind {
            Kind::One { to } | Kind::Links { to } => (to, None),
            Kind::Many { to, inverse } => (to, Some(inverse)),
            _ => return Ok(()),
        };
        let target = self.model_named(to)?;
        if self.reg.model_def(target)?.closed && !self.reg.model_def(def.model)?.closed {
            return Err(Error::Bug(format!(
                "{to}은(는) 닫힌 모델이라 연결할 수 없습니다."
            )));
        }
        self.change_field(no, |def| def.target = Some(target));
        let Some(inverse) = inverse else {
            return Ok(());
        };
        let back = self.reg.named(self.reg.model_def(target)?, inverse)?;
        let own = &self.reg.model_def(def.model)?.name;
        let points_here = match &self.reg.def(back)?.kind {
            Kind::One { to } | Kind::Links { to } => to == own,
            _ => false,
        };
        if !points_here {
            return Err(Error::Bug(format!(
                "{to}.{inverse}는 {own}을(를) 가리키는 many2one이나 many2many가 아닙니다."
            )));
        }
        let back_def = self.reg.def(back)?;
        if !back_def.stored {
            return Err(Error::Bug(format!(
                "{to}.{inverse}는 저장하는 필드여야 합니다."
            )));
        }
        let writable = back_def.writable;
        self.change_field(no, |def| {
            def.inverse = Some(back);
            def.writable = writable;
            def.readonly |= !writable;
        });
        Ok(())
    }

    /// Puts the real path and the kind of what it shows into a related field.
    fn link_related(&mut self, no: FieldNo, open: &mut Vec<FieldNo>) -> Res<()> {
        let def = self.reg.def(no)?;
        let Kind::Related { path } = def.kind.clone() else {
            return Ok(());
        };
        if open.contains(&no) {
            return Err(Error::Bug(format!(
                "{path} 경로가 자기 자신으로 돌아옵니다."
            )));
        }
        open.push(no);
        let mut here = def.model;
        let mut groups: Vec<Vec<String>> = Vec::new();
        let mut names = path.split('.').peekable();
        while let Some(name) = names.next() {
            let step = self.reg.named(self.reg.model_def(here)?, name)?;
            self.link_related(step, open)?;
            let step = self.reg.def(step)?;
            groups.extend(step.groups.clone().filter(|own| !groups.contains(own)));
            if names.peek().is_none() {
                break;
            }
            let single = matches!(step.kind, Kind::One { .. });
            here = step.target.filter(|_| single).ok_or_else(|| {
                Error::Bug(format!(
                    "{path} 경로 중간의 {name}은(는) many2one이 아닙니다."
                ))
            })?;
        }
        open.pop();
        let steps = self.reg.walk(self.reg.def(no)?.model, &path)?;
        let last = steps
            .last()
            .copied()
            .ok_or_else(|| Error::Bug("경로가 비어 있습니다.".to_string()))?;
        if groups.len() > 1 && self.reg.def(no)?.groups.is_none() {
            return Err(Error::Bug(format!(
                "{path} 경로의 필드마다 볼 수 있는 그룹이 다릅니다. groups를 직접 정하십시오."
            )));
        }
        let shown = self.reg.def(last)?.clone();
        if self.reg.def(no)?.stored && shown.kind.is_x2many() {
            return Err(Error::Bug(
                "여러 건을 가리키는 related 필드는 저장할 수 없습니다.".to_string(),
            ));
        }
        self.change_field(no, |def| {
            def.path = steps;
            def.kind = shown.kind;
            def.shown = def.shown.or(shown.shown);
            def.target = shown.target;
            def.inverse = shown.inverse;
            def.readonly |= shown.readonly;
            def.writable &= shown.writable;
            if def.groups.is_none() {
                def.groups = groups.pop();
            }
        });
        Ok(())
    }

    fn link_currency(&mut self, no: FieldNo, def: &FieldDef) -> Res<()> {
        let Kind::Money { currency } = &def.kind else {
            return Ok(());
        };
        // A related amount has its currency next to the original.
        let shown = def.path.last().copied().unwrap_or(no);
        let model = self.reg.def(shown)?.model;
        let mut steps = def.path.clone();
        steps.pop();
        steps.extend(self.reg.walk(model, currency)?);
        let target = match steps.last() {
            Some(last) => self.reg.def(*last)?.target,
            None => None,
        };
        let rounding = target
            .and_then(|target| self.reg.model_def(target).ok())
            .and_then(|target| target.names.get("rounding"))
            .and_then(|rounding| self.reg.def(*rounding).ok());
        if !rounding.is_some_and(|def| matches!(def.kind, Kind::Dec { .. })) {
            return Err(Error::Bug(format!(
                "{currency}는 decimal 필드 rounding이 있는 통화를 가리켜야 합니다."
            )));
        }
        self.change_field(no, |def| def.currency = steps);
        Ok(())
    }
}

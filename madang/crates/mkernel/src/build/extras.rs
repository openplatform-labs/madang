//! Whether companies can add something where a module lets them, see `Builder::take_extras`.

use super::Linker;
use crate::def::extras::ExtraPlace;
use crate::def::kind::Kind;
use mbase::{Error, Res};

const COMPANY: &str = "res.company";

impl Linker {
    pub(super) fn check_extras(&mut self) {
        for place in self.reg.extras.clone().into_values() {
            let result = self.check_extra_place(&place);
            self.keep(&place.model, result);
        }
    }

    fn check_extra_place(&self, place: &ExtraPlace) -> Res<()> {
        let wrong = |text: String| Err(Error::Bug(text));
        let model = self.reg.model(&place.model)?;
        let is_own = ["ir.", "mail.", "res.", "ui."];
        if model.closed || is_own.iter().any(|it| model.name.starts_with(it)) {
            return wrong("마당이 스스로 쓰는 모델에는 항목을 더할 수 없습니다.".to_string());
        }
        let steps = self.reg.walk(model.no, &place.company)?;
        let mut last = None;
        for step in &steps {
            let step = self.reg.def(*step)?;
            if !matches!(step.kind, Kind::One { .. }) {
                return wrong(format!("{}: 한 회사에 가지 않습니다.", place.company));
            }
            last = step.target;
        }
        if last.is_none() || last != self.reg.names.get(COMPANY).copied() {
            return wrong(format!("{}: 한 회사에 가지 않습니다.", place.company));
        }
        Ok(())
    }
}

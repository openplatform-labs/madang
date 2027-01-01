//! To which documents of a module each company may add something of its own. See `mkernel::Builder::take_extras`.

use super::{ExtrasDecl, KindDecl, Names, Package};
use crate::fault::{Faults, Got};
use crate::parse::Cursor;
use crate::text::Line;

const COMPANY: &str = "res.company";

/// `extras project.task in project_id.company_id`
pub fn extras(at: &mut Cursor<'_>, line: &Line, names: &mut Names) -> Got<ExtrasDecl> {
    let model = at.name()?;
    at.must_word("in")?;
    let company = at.name()?;
    at.end()?;
    super::alone(line)?;
    names.take(line.no, "extras", &model)?;
    Ok(ExtrasDecl {
        line: line.no,
        model,
        company,
    })
}

/// Once everything is read: whether the way leads from the document to its company, through documents of the module.
pub fn check(package: &Package, faults: &mut Faults) {
    for decl in &package.extras {
        faults.rule = format!("extras {}", decl.model);
        let own = |name: &str| {
            let mut models = package.models.iter();
            models.find(|it| it.is_new && it.name == name)
        };
        let mut here = own(&decl.model);
        if here.is_none() {
            faults.add(
                decl.line,
                &format!("{}: 이 모듈의 모델이 아닙니다.", decl.model),
            );
            continue;
        }
        let mut last = "";
        for name in decl.company.split('.') {
            let field = here.and_then(|it| it.fields.iter().find(|it| it.name == name));
            let Some(KindDecl::Link(to)) = field.map(|it| &it.kind) else {
                last = "";
                break;
            };
            last = to;
            here = own(to);
        }
        if last != COMPANY {
            faults.add(
                decl.line,
                &format!("{}: 문서의 회사로 가는 link가 아닙니다.", decl.company),
            );
        }
    }
    faults.rule = String::new();
}

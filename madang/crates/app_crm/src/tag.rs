//! Words to find chances and orders by.

use crate::{MANAGER, OWN, SETUP};
use mbase::Res;
use mkernel::*;
use mui::*;

pub const MODEL: &str = "crm.tag";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "영업 태그")
        .field("name", text("이름").required())
        .field("active", boolean("사용").default(true))
        .order("name")
        .unique(&["name"], "'이름'이 같은 태그가 이미 있습니다.")
        .permit(OWN, "cru", Domain::All)
        .permit(MANAGER, "crud", Domain::All)
        .done()
}

pub(crate) fn screens(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "영업 태그")
            .stage(SETUP)
            .groups(&[MANAGER])
            .columns(&["name"])
            .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
            .new_button("새 태그")
            .empty("태그가 없습니다. 기회를 나누어 찾을 말을 만드십시오."),
    );
    s.form(FormView::new(MODEL).section(Section::new("main", "태그").fields(&["name"])));
}

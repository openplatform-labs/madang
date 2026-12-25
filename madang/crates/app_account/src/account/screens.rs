use super::MODEL;
use crate::SETUP;
use mkernel::field;
use mui::*;

pub(crate) fn screens(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "계정과목")
            .stage(SETUP)
            .columns(&["code", "name", "type"])
            .column(Column::new("can_match").hide_narrow())
            .column(Column::new("currency_id").hide_narrow())
            .facet_each("group")
            .facet(Facet::new(
                "matched",
                "맞춤 사용",
                field("can_match").eq(true),
            ))
            .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
            .group_by(&["type", "group"])
            .new_button("새 계정과목"),
    );
    s.form(
        FormView::new(MODEL)
            .facts(&["type", "group"])
            .next("show_lines")
            .section(
                Section::new("main", "계정과목")
                    .fields(&[
                        "code",
                        "name",
                        "type",
                        "can_match",
                        "currency_id",
                        "company_id",
                    ])
                    .item(Item::new("note").wide()),
            ),
    );
}

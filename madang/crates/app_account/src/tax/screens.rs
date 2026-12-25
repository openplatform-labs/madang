use super::MODEL;
use crate::{READER, SETUP};
use mkernel::field;
use mui::*;

pub(crate) fn screens(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "세금")
            .stage(SETUP)
            .groups(&[READER])
            .columns(&["name", "use", "kind", "amount", "price_included"])
            .column(Column::new("vat").hide_narrow())
            .column(Column::new("account_id").hide_narrow())
            .facet_each("use")
            .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
            .new_button("새 세금"),
    );
    let is_group = field("kind").eq("group");
    let is_single = field("kind").ne("group");
    s.form(
        FormView::new(MODEL)
            .kind("use")
            .facts(&["kind", "amount"])
            .section(
                Section::new("main", "세금")
                    .fields(&["name", "use", "kind"])
                    .item(Item::new("amount").when(is_single.clone()))
                    .item(Item::new("member_ids").when(is_group).wide())
                    .item(Item::new("account_id").when(is_single.clone()))
                    .fields(&["vat"]),
            )
            .section(
                Section::new("more", "계산 순서")
                    .item(Item::new("price_included").when(is_single.clone()))
                    .item(Item::new("affects_next").when(is_single.clone()))
                    .item(Item::new("affected").when(is_single))
                    .fields(&["sequence", "company_id"]),
            ),
    );
}

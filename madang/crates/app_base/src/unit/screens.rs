use super::MODEL;
use crate::rail::PRODUCTS;
use mkernel::field;
use mui::*;

pub(crate) fn screens(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "단위")
            .stage(PRODUCTS)
            .columns(&["name", "summary", "root_id", "step"])
            .facet(Facet::new("base", "기준 단위", field("root_id").is_empty()))
            .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
            .group_by(&["root_id"])
            .new_button("새 단위"),
    );
    let has_root = field("root_id").is_set();
    s.form(
        FormView::new(MODEL)
            .no_links()
            .facts(&["summary"])
            .section(
                Section::new("main", "단위")
                    .fields(&["name"])
                    .item(Item::new("root_id").once())
                    .item(Item::new("size").when(has_root.clone()).once())
                    .item(Item::new("per").when(has_root).once())
                    .fields(&["step"]),
            )
            .lines(
                Lines::new("unit_ids", "바꿀 수 있는 단위")
                    .columns(&["name", "summary", "step"])
                    .readonly()
                    .empty("이 단위를 기준으로 하는 단위가 없습니다."),
            ),
    );
}

use super::SETUP;
use crate::{location, warehouse};
use mkernel::field;
use mui::*;

pub(super) fn screens(s: &mut Screens) {
    s.stage_group("base", SETUP, "창고 설정");
    s.list(
        ListView::new(warehouse::MODEL, "창고")
            .stage(SETUP)
            .columns(&["name", "code"])
            .column(Column::new("partner_id").hide_narrow())
            .columns(&["stock_id"])
            .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
            .new_button("새 창고"),
    );
    s.form(
        FormView::new(warehouse::MODEL)
            .facts(&["code", "stock_id"])
            .section(
                Section::new("main", "창고")
                    .fields(&["name", "code", "partner_id"])
                    .item(Item::new("company_id").once())
                    .item(Item::new("stock_id").when(field("stock_id").is_set()))
                    .fields(&["active"]),
            )
            .no_copy(),
    );
    s.list(
        ListView::new(location::MODEL, "위치")
            .stage(SETUP)
            .columns(&["full_name", "kind"])
            .column(Column::new("warehouse_id").hide_narrow())
            .facet(
                Facet::new(
                    "ours",
                    "우리 위치",
                    field("kind").is_in(["internal", "view", "transit"]),
                )
                .group("side"),
            )
            .facet(
                Facet::new(
                    "outside",
                    "바깥",
                    field("is_counted").eq(false).and(field("kind").ne("view")),
                )
                .group("side"),
            )
            .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
            .selected(&["ours"])
            .group_by(&["warehouse_id", "kind"])
            .new_button("새 위치"),
    );
    s.form(
        FormView::new(location::MODEL)
            .title("full_name")
            .facts(&["kind", "warehouse_id"])
            .section(
                Section::new("main", "위치")
                    .fields(&["name", "parent_id", "kind", "company_id"])
                    .fields(&["warehouse_id", "active"]),
            )
            .lines(
                Lines::new("child_ids", "하위 위치")
                    .columns(&["name", "kind"])
                    .readonly()
                    .empty("하위 위치가 없습니다."),
            ),
    );
}

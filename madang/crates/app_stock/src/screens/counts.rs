use crate::count;
use mkernel::field;
use mui::*;

pub(super) fn screens(s: &mut Screens) {
    s.button(
        count::MODEL,
        "enter",
        Button::new().icon(Icon::Edit).asks("stock.count.enter"),
    );
    s.button(count::MODEL, "post", Button::new().icon(Icon::Check));
    s.button(count::MODEL, "cancel", Button::new().danger());
    s.list(
        ListView::new(count::MODEL, "실사")
            .stage("stock")
            .column(Column::new("product_id.full_name").label("상품"))
            .columns(&["location_id", "lot_id"])
            .columns(&["result"])
            .column(Column::new("unit_id").unit_of("result"))
            .columns(&["state"])
            .column(Column::new("date").hide_narrow())
            .column(Column::new("user_id").hide_narrow())
            .facet(
                Facet::new(
                    "unfinished",
                    "할 것",
                    field("state").is_in(["open", "counted"]),
                )
                .group("state"),
            )
            .facet_each("state")
            .facet(Facet::new("off", "차이 있음", field("difference").ne(0)))
            .group_by(&["location_id", "state", "user_id", "date:month"])
            .selected(&["unfinished"])
            .todo("state:open")
            .bulk("enter")
            .bulk("post")
            .bulk("cancel")
            .new_button("새 실사")
            .not_searched()
            .empty("셀 것이 없습니다. 재고 현황에서 고르거나 위치에서 실사를 시작하십시오. 처음 쓸 때의 재고는 '새 실사'로 적습니다."),
    );
    let is_new = field("state").is_in(["open", "counted"]);
    // Who counts writes down what is there, without looking at what should be there.
    let is_found = field("state").ne("open");
    s.form(
        FormView::new(count::MODEL)
            .title("label")
            .track("state", &["cancelled"])
            .facts(&["location_id", "result"])
            .next_when("enter", field("state").eq("open"))
            .next("post")
            .warning(
                Tone::Info,
                "창고 관리자가 확정하면 재고가 센 수량으로 바뀝니다.",
                field("state").eq("counted"),
            )
            .section(
                Section::new("main", "실사")
                    .item(Item::new("product_id").once())
                    .item(Item::new("location_id").once())
                    .item(Item::new("lot_id").once())
                    .item(Item::new("counted").when(is_found.clone()))
                    .item(Item::new("book").when(is_found.clone()))
                    .item(Item::new("difference").when(is_found))
                    .fields(&["unit_id"])
                    .fields(&["date", "user_id"])
                    .item(Item::new("note").wide())
                    .item(Item::new("move_id").when(field("move_id").is_set())),
            )
            .locked_when(is_new.negate())
            .no_copy(),
    );
}

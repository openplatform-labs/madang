use super::STAGE;
use crate::line::{BY_AMOUNT, MODEL};
use mkernel::{Domain, field, today};
use mui::*;

pub(super) fn screens(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "발주 품목")
            .stage(STAGE)
            .only(field("kind").eq("item"))
            .columns(&["order_id", "partner_id"])
            .column(Column::new("product_id.full_name").label("상품"))
            .columns(&["quantity"])
            .column(Column::new("unit_id").unit_of("quantity"))
            .column(Column::new("to_receive").label("받을 것").hide_zero())
            .column(Column::new("to_bill").hide_zero().hide_narrow())
            .column(Column::new("open_amount").hide_zero().hide_narrow())
            .column(Column::new("awaited").due())
            .column(Column::new("untaxed").sum())
            .facet(Facet::new("coming", "받을 것", is_coming()).group("next"))
            .facet(Facet::new("late", "늦음", is_late()).group("next"))
            .facet(
                Facet::new(
                    "to_bill",
                    "청구서 대기",
                    field("to_bill").ne(0).or(field("open_amount").ne(0)),
                )
                .group("next"),
            )
            .facet(Facet::new(
                "asked",
                "발주 전",
                field("state").is_in(["draft", "sent", "to_approve"]),
            ))
            .selected(&["coming"])
            .group_by(&["partner_id", "product_id", "warehouse_id"])
            .group_by(&["ordered_date:month"])
            .sort("expected, id")
            .chart(ChartView::bar("ordered_date:month").sum("book_untaxed"))
            .no_new_button()
            .not_searched()
            .empty("발주한 품목이 없습니다."),
    );
    s.form(
        FormView::new(MODEL)
            .title("label")
            .facts(&["order_id", "partner_id", "expected", "state"])
            .flow_of("order_id")
            .section(
                Section::new("main", "품목")
                    .fields(&["order_id", "product_id", "name"])
                    .fields(&["quantity", "unit_id", "unit_price"])
                    .item(Item::new("discount").when(field("discount").ne(0)))
                    .fields(&["tax_ids", "untaxed", "tax", "total"]),
            )
            .section(
                Section::new("progress", "진행")
                    .fields(&["received", "to_receive", "billed", "to_bill"])
                    .item(Item::new("billed_amount").when(field("basis").eq(BY_AMOUNT)))
                    .item(Item::new("open_amount").when(field("basis").eq(BY_AMOUNT)))
                    .fields(&["basis", "ordered_date", "warehouse_id"]),
            )
            .lines(
                Lines::new("move_ids", "입고")
                    .columns(&["transfer_id", "date", "quantity", "unit_id"])
                    .columns(&["product_unit_id"])
                    .column(LineField::new("done").hide_zero())
                    .columns(&["state"])
                    .readonly()
                    .empty("아직 입고가 없습니다."),
            )
            .lines(
                Lines::new("bill_item_ids", "청구서")
                    .columns(&["item_of", "date", "quantity", "unit_id", "unit_price"])
                    .columns(&["untaxed"])
                    .readonly()
                    .empty("아직 청구서가 없습니다."),
            )
            .locked_when(Domain::All)
            .no_create()
            .no_copy()
            .no_delete(),
    );
}

fn is_coming() -> Domain {
    field("to_receive").gt(0)
}

fn is_late() -> Domain {
    is_coming().and(field("expected").lt(today()))
}

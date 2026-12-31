use super::MODEL;
use crate::STAGE;
use crate::order::{CONFIRMED, LINES};
use app_crm::{MANAGER, OWN};
use mkernel::{field, me, today};
use mui::*;

pub(crate) fn screens(s: &mut Screens) {
    let is_late = field("planned").gt(0).and(field("ship_date").lt(today()));
    s.list(
        ListView::new(MODEL, "주문 품목")
            .named(LINES)
            .stage(STAGE)
            .groups(&[OWN])
            .only(field("state").eq(CONFIRMED).and(field("kind").eq("item")))
            .column(Column::new("order_id").label("주문"))
            .column(Column::new("product_id.full_name").label("상품"))
            .columns(&["partner_id"])
            .column(Column::new("quantity"))
            .column(Column::new("unit_id").hide_narrow())
            .column(Column::new("delivered").hide_zero().hide_narrow())
            .column(Column::new("planned").hide_zero())
            .column(Column::new("to_invoice").hide_zero().hide_narrow())
            .column(Column::new("open_amount").hide_zero().hide_narrow())
            .column(Column::new("ship_date").due_while(field("planned").gt(0)))
            .column(Column::new("untaxed").sum())
            .column(Column::new("margin").sum().hide_narrow())
            .facet(Facet::new("shipping", "보낼 것", field("planned").gt(0)).group("delivery"))
            .facet(
                Facet::new("missing", "출고 계획 없음", field("missing").gt(0)).group("delivery"),
            )
            .facet(Facet::new("late", "출고 늦음", is_late).group("delivery"))
            .facet(Facet::new(
                "due",
                "청구할 것",
                field("to_invoice").ne(0).or(field("open_amount").ne(0)),
            ))
            .facet(Facet::new("mine", "내 담당", field("user_id").eq(me())))
            .sort("confirmed_on desc, id desc")
            .group_by(&[
                "product_id",
                "category_id",
                "partner_id",
                "user_id",
                "confirmed_on:month",
            ])
            .chart(ChartView::bar("product_id").sum("book_untaxed"))
            .no_new_button()
            .not_searched()
            .empty("주문한 품목이 없습니다."),
    );
    s.form(
        FormView::new(MODEL)
            .no_create()
            .no_copy()
            .no_delete()
            .flow_of("order_id")
            .facts(&["order_id", "partner_id", "confirmed_on"])
            .locked_when(field("id").is_set())
            .section(
                Section::new("main", "품목")
                    .fields(&["product_id", "option_ids"])
                    .item(Item::new("name").wide())
                    .fields(&["quantity", "unit_id", "unit_price"])
                    .item(told("discount"))
                    .fields(&["tax_ids", "untaxed", "tax", "total"]),
            )
            .section(
                Section::new("progress", "출고와 청구")
                    .item(told("delivered"))
                    .item(told("returned"))
                    .item(told("planned"))
                    .item(told("missing"))
                    .fields(&["invoice_rule"])
                    .item(told("invoiced"))
                    .item(told("to_invoice"))
                    .item(told("invoiced_amount"))
                    .item(told("open_amount")),
            )
            .section(
                Section::new("margin", "이익")
                    .groups(&[MANAGER])
                    .fields(&["unit_cost", "margin"]),
            ),
    );
}

/// A figure that says nothing as long as it is zero.
fn told(path: &str) -> Item {
    Item::new(path).when(field(path).ne(0))
}

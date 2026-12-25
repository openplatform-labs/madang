use crate::{MANAGER, lot, quant, reorder, value};
use mkernel::{Domain, field};
use mui::*;

pub(super) fn screens(s: &mut Screens) {
    s.list(quants());
    s.form(quant_form());
    s.list(rules());
    s.form(
        FormView::new(reorder::MODEL)
            .title("label")
            .facts(&["forecast", "suggested"])
            .section(
                Section::new("main", "보충 규칙")
                    .fields(&["product_id", "warehouse_id", "min", "max", "multiple"])
                    .fields(&["active"]),
            )
            .section(Section::new("now", "지금").fields(&[
                "on_hand",
                "free",
                "forecast",
                "planned",
                "suggested",
            ])),
    );
    s.list(lots());
    s.form(lot_form());
    s.list(values());
    s.form(
        FormView::new(value::MODEL)
            .title("label")
            .facts(&["date", "kind"])
            .amount("재고 금액 변동", "total")
            .section(
                Section::new("main", "내역")
                    .fields(&["product_id", "transfer_id", "partner_id", "date"])
                    .fields(&["quantity", "amount", "correction", "total"])
                    .fields(&["quantity_after", "value_after", "cost", "note"]),
            )
            .locked_when(Domain::All)
            .no_create()
            .no_copy()
            .no_delete(),
    );
}

fn quants() -> ListView {
    ListView::new(quant::MODEL, "재고 현황")
        .stage("stock")
        .column(Column::new("product_id.full_name").label("상품"))
        .column(Column::new("product_id.code").hide_narrow())
        .columns(&["location_id", "lot_id", "quantity"])
        .column(Column::new("reserved").hide_zero().hide_narrow())
        .columns(&["free"])
        .column(Column::new("unit_id").unit_of("free"))
        .column(Column::new("since").hide_narrow())
        .facet(Facet::new("free", "가용 있음", field("free").gt(0)))
        .facet(Facet::new("reserved", "예약 있음", field("reserved").gt(0)))
        .facet(Facet::new("minus", "마이너스", field("quantity").lt(0)))
        .group_by(&["warehouse_id", "location_id", "category_id", "product_id"])
        .mark(Tone::Bad, field("quantity").lt(0))
        .bulk("count")
        .board(
            BoardView::by("location_id")
                .title("product_id.full_name")
                .second("lot_id")
                .note(&["quantity", "unit_id"])
                .badges(&["reserved"]),
        )
        .chart(ChartView::bar("category_id"))
        .no_new_button()
        .not_searched()
        .empty(
            "재고가 없습니다. 입고를 완료하거나, 이미 있는 재고를 실사로 적으면 여기에 보입니다.",
        )
}

fn quant_form() -> FormView {
    FormView::new(quant::MODEL)
        .title("label")
        .facts(&["location_id", "lot_id", "quantity", "free"])
        .next_when("move", Domain::Nothing)
        .next_when("count", Domain::Nothing)
        .section(
            Section::new("main", "재고")
                .fields(&["product_id", "location_id", "lot_id", "since"])
                .fields(&["quantity", "reserved", "free", "unit_id"]),
        )
        .locked_when(Domain::All)
        .no_create()
        .no_copy()
        .no_delete()
}

fn rules() -> ListView {
    ListView::new(reorder::MODEL, "보충")
        .stage("stock")
        .column(Column::new("product_id.full_name").label("상품"))
        .column(Column::new("warehouse_id").hide_narrow())
        .columns(&["on_hand", "forecast"])
        .column(Column::new("min").hide_narrow())
        .column(Column::new("max").hide_narrow())
        .columns(&["suggested"])
        .column(Column::new("unit_id").unit_of("suggested"))
        .facet(Facet::new("short", "모자람", field("suggested").gt(0)))
        .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
        .group_by(&["warehouse_id"])
        .selected(&["short"])
        .todo("short")
        .new_button("새 규칙")
        .empty("모자란 상품이 없습니다.")
}

fn lots() -> ListView {
    ListView::new(lot::MODEL, "로트·일련번호")
        .stage("stock")
        .columns(&["name"])
        .column(Column::new("product_id.full_name").label("상품"))
        .columns(&["quantity"])
        .column(Column::new("unit_id").unit_of("quantity"))
        .column(Column::new("note").hide_narrow())
        .facet(Facet::new("there", "재고 있음", field("quantity").gt(0)))
        .group_by(&["product_id"])
        .selected(&["there"])
        .new_button("새 번호")
        .empty("번호로 관리하는 상품을 입고하면 여기에 보입니다.")
}

/// Where a lot came from and where it went.
fn lot_form() -> FormView {
    FormView::new(lot::MODEL)
        .facts(&["product_id", "quantity"])
        .section(
            Section::new("main", "로트·일련번호")
                .fields(&["name", "product_id"])
                .item(Item::new("note").wide()),
        )
        .lines(
            Lines::new("quant_ids", "있는 곳")
                .columns(&["location_id", "quantity"])
                .column(LineField::new("reserved").hide_zero())
                .readonly()
                .empty("남은 재고가 없습니다."),
        )
        .lines(
            Lines::new("line_ids", "입출고 내역")
                .columns(&["date", "transfer_id", "partner_id", "place"])
                .column(LineField::new("reserved").hide_zero())
                .column(LineField::new("done").hide_zero())
                .columns(&["unit_id"])
                .readonly()
                .empty("입출고가 없습니다."),
        )
        .no_copy()
}

fn values() -> ListView {
    ListView::new(value::MODEL, "재고 금액 내역")
        .stage("stock")
        .groups(&[MANAGER])
        .columns(&["date"])
        .column(Column::new("product_id.full_name").label("상품"))
        .columns(&["kind"])
        .column(Column::new("transfer_id").hide_narrow())
        .columns(&["quantity"])
        .column(Column::new("total").sum())
        .column(Column::new("cost").hide_narrow())
        .column(Column::new("value_after").hide_narrow())
        .facet_each("kind")
        .group_by(&["product_id", "category_id", "kind", "date:month"])
        .chart(
            ChartView::bar("date:month")
                .sum("total")
                .series("kind")
                .stacked(),
        )
        .no_new_button()
        .not_searched()
        .empty("아직 입출고가 없습니다.")
}

use crate::{MANAGER, line, moves, state, transfer};
use mkernel::{Domain, field, today, vals};
use mui::*;

pub(super) fn screens(s: &mut Screens) {
    s.button(
        transfer::MODEL,
        "complete",
        Button::new()
            .icon(Icon::Truck)
            .label_when(field("kind").eq("out"), "출고 완료")
            .label_when(field("kind").eq("in"), "입고 완료")
            .label_when(field("kind").eq("internal"), "이동 완료"),
    );
    s.button(transfer::MODEL, "confirm", Button::new().icon(Icon::Check));
    s.button(transfer::MODEL, "return", Button::new().icon(Icon::Undo));
    s.button(transfer::MODEL, "cancel", Button::new().danger());
    s.list(
        work("stock.out", "출고", "out")
            .new_button("새 출고")
            .empty("보낼 물건이 없습니다."),
    );
    s.list(
        work("stock.in", "입고", "in")
            .new_button("새 입고")
            .empty("받을 물건이 없습니다."),
    );
    s.list(all());
    s.list(lines());
    s.form(form());
    s.form(move_form());
    s.form(line_form());
}

/// What is to be done today comes first.
fn work(key: &str, title: &str, kind: &str) -> ListView {
    common(
        ListView::new(transfer::MODEL, title)
            .named(key)
            .stage("stock"),
    )
    .only(field("kind").eq(kind))
    .defaults(vals! { "kind" => kind })
    .selected(&["open"])
    .todo("now")
    .board(
        BoardView::by("state")
            .title("partner_id")
            .second("summary")
            .note(&["name"])
            .badges(&["date"])
            .folded(&["done", "cancelled"])
            .moves(Moves::each(&[
                ("done", "complete"),
                ("cancelled", "cancel"),
            ])),
    )
    .chart(ChartView::bar("date:week").series("state").stacked())
}

fn common(list: ListView) -> ListView {
    list.columns(&["name", "partner_id", "summary"])
        .column(Column::new("origin").hide_narrow())
        .column(Column::new("date").due_while(open()))
        .columns(&["state"])
        .facet(Facet::new("open", "할 것", field("state").is_in(state::UNFINISHED)).group("when"))
        .facet(Facet::new("now", "지금 처리", now()).group("when"))
        .facet(Facet::new("late", "늦음", open().and(field("date").lt(today()))).group("when"))
        .facet(Facet::new("back", "반품", field("return_of_id").is_set()))
        .facet_each("state")
        .group_by(&["partner_id", "warehouse_id", "state", "date:week"])
        .sort("date, id")
        .bulk("complete")
        .bulk("confirm")
}

fn open() -> Domain {
    field("state").is_in(state::OPEN)
}

fn due() -> Domain {
    open().and(field("date").le(today()))
}

/// Due, with goods there: what somebody can do at once.
fn now() -> Domain {
    due().and(field("state").ne("waiting"))
}

fn all() -> ListView {
    let list = ListView::new(transfer::MODEL, "모든 입출고")
        .stage("stock")
        .columns(&["kind"]);
    common(list)
        .column(Column::new("warehouse_id").hide_narrow())
        .facet_each("kind")
        .sort("date desc, id desc")
        .chart(ChartView::bar("date:week").series("kind").stacked())
        .new_button("새 이동")
        .defaults(vals! { "kind" => "internal" })
}

fn lines() -> ListView {
    ListView::new(line::MODEL, "입출고 내역")
        .stage("stock")
        .only(field("done").gt(0))
        .columns(&["date", "transfer_id"])
        .column(Column::new("product_id.full_name").label("상품"))
        .column(Column::new("lot_id").hide_narrow())
        .columns(&["done"])
        .column(Column::new("unit_id").unit_of("done"))
        .columns(&["place"])
        .column(Column::new("partner_id").hide_narrow())
        .facet_each("kind")
        .facet(Facet::new(
            "adjusted",
            "실사 조정",
            field("transfer_id").is_empty(),
        ))
        .group_by(&["product_id", "partner_id", "date:month"])
        .no_new_button()
        .not_searched()
        .empty("아직 입출고가 없습니다.")
}

fn form() -> FormView {
    let is_draft = field("state").eq("draft");
    let is_fixed = is_draft.clone().negate();
    let is_ready = field("state").is_in(["ready", "partial"]);
    let goes_to_somebody = field("kind").eq("out").and(field("partner_id").is_set());
    FormView::new(transfer::MODEL)
        .kind("kind")
        .track("state", &["cancelled"])
        .may_skip(&["waiting", "partial"])
        .edit_first_when(is_draft.and(field("move_ids").is_empty()))
        .date("date")
        .facts(&["partner_id", "date", "done_date", "origin"])
        .next("confirm")
        .next_when("complete", is_ready)
        .next_when("claim", field("state").eq("waiting"))
        .next_when("enter", Domain::Nothing)
        .next_when("return", Domain::Nothing)
        .warning_with(
            Tone::Warn,
            "재고가 모자랍니다. 입고되면 저절로 배정됩니다. 급하면 다른 출고의 예약을 가져올 수 있습니다.",
            field("state")
                .is_in(["waiting", "partial"])
                .and(field("kind").eq("out")),
            "claim",
        )
        .locked_when(field("state").is_in(["done", "cancelled"]))
        .step(Step::this("transfer", "입출고"))
        .step(Step::new("rest", "나머지", "backorder_ids"))
        .step(Step::new("return", "반품", "return_ids"))
        .section(
            Section::new("main", "입출고")
                .item(Item::new("kind").once())
                .fields(&["partner_id", "date", "origin"])
                .item(
                    Item::new("partner_id.address")
                        .label("주소")
                        .wide()
                        .when(goes_to_somebody),
                )
                .item(Item::new("backorder_of_id").when(field("backorder_of_id").is_set()))
                .item(Item::new("return_of_id").when(field("return_of_id").is_set())),
        )
        .lines(
            Lines::new("move_ids", "품목")
                .column(
                    LineField::new("product_id")
                        .wide()
                        .readonly_when(is_fixed.clone()),
                )
                .column(
                    LineField::new("quantity")
                        .narrow()
                        .readonly_when(is_fixed.clone()),
                )
                .column(
                    LineField::new("unit_id")
                        .narrow()
                        .readonly_when(is_fixed.clone()),
                )
                .column(
                    LineField::new("product_unit_id")
                        .narrow()
                        .readonly()
                        .when(field("is_converted").eq(true).and(has_goods())),
                )
                .column(
                    LineField::new("available")
                        .internal()
                        .narrow()
                        .readonly()
                        .when(field("state").is_in(state::UNFINISHED).and(field("kind").ne("in"))),
                )
                .column(LineField::new("reserved").internal().narrow().readonly().hide_zero())
                .column(LineField::new("done").narrow().readonly().hide_zero())
                .column(
                    LineField::new("unit_cost")
                        .internal()
                        .groups(&[MANAGER])
                        .readonly_when(is_fixed.clone()),
                )
                .fixed_when(is_fixed.clone())
                .empty("품목이 없습니다. 상품을 골라 줄을 더하십시오."),
        )
        .lines(
            Lines::new("line_ids", "위치와 로트")
                .column(LineField::new("product_id").wide())
                .column(
                    LineField::new("source_id")
                        .internal_when(goes_out())
                        .when(field("kind").ne("in")),
                )
                .column(
                    LineField::new("target_id")
                        .internal_when(goes_out())
                        .when(field("kind").ne("out")),
                )
                .columns(&["lot_id"])
                .column(LineField::new("reserved").hide_zero())
                .column(LineField::new("done").hide_zero())
                .columns(&["unit_id"])
                .readonly()
                .sort("source_id.full_name, id")
                .when(field("state").ne("draft").and(has_goods()))
                .internal_when(goes_out().and(field("line_ids").none(field("lot_id").is_set())))
                .empty("아직 배정한 재고가 없습니다."),
        )
        .section(
            Section::new("places", "위치")
                .internal_when(goes_out())
                .item(Item::new("warehouse_id").readonly_when(is_fixed.clone()))
                .item(Item::new("source_id").readonly_when(is_fixed.clone()))
                .item(Item::new("target_id").readonly_when(is_fixed)),
        )
        .section(Section::new("more", "메모").item(Item::new("note").wide()))
}

/// The paper goes along to somebody else, to whom the names of our shelves mean nothing.
fn goes_out() -> Domain {
    field("kind").eq("out")
}

/// What arrives has no place and no lot before it is there.
fn has_goods() -> Domain {
    field("kind").ne("in").or(field("state").eq("done"))
}

fn move_form() -> FormView {
    FormView::new(moves::MODEL)
        .title("label")
        .track("state", &["cancelled"])
        .may_skip(&["waiting", "partial"])
        .facts(&["transfer_id", "partner_id", "date"])
        .section(
            Section::new("main", "품목")
                .fields(&["product_id", "transfer_id", "quantity", "unit_id"])
                .fields(&["needed", "reserved", "done"])
                .fields(&["source_id", "target_id", "done_date"])
                .item(Item::new("unit_cost").groups(&[MANAGER]))
                .fields(&["return_of_id"]),
        )
        .lines(
            Lines::new("line_ids", "위치와 로트")
                .columns(&["source_id", "target_id", "lot_id"])
                .column(LineField::new("reserved").hide_zero())
                .column(LineField::new("done").hide_zero())
                .readonly()
                .sort("source_id.full_name, id"),
        )
        .locked_when(Domain::All)
        .no_create()
        .no_copy()
        .no_delete()
}

fn line_form() -> FormView {
    FormView::new(line::MODEL)
        .title("label")
        .facts(&["transfer_id", "date"])
        .section(
            Section::new("main", "내역")
                .fields(&["product_id", "lot_id", "done", "unit_id"])
                .fields(&["source_id", "target_id", "date"])
                .fields(&["transfer_id", "partner_id"]),
        )
        .locked_when(Domain::All)
        .no_create()
        .no_copy()
        .no_delete()
}

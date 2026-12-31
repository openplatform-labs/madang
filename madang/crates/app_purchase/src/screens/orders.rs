use super::STAGE;
use crate::order::{EDITABLE, MODEL, is_late, is_open, is_owed, waits_for_bill, waits_for_refund};
use mkernel::{Domain, field, me};
use mui::*;

pub(super) fn screens(s: &mut Screens) {
    s.button(MODEL, "send", Button::new().icon(Icon::Send));
    s.button(MODEL, "confirm", Button::new().icon(Icon::Check));
    s.button(MODEL, "approve", Button::new().icon(Icon::Check));
    s.button(
        MODEL,
        "reject",
        Button::new().danger().asks("purchase.reject"),
    );
    s.button(MODEL, "receive", Button::new().icon(Icon::Truck));
    s.button(
        MODEL,
        "bill",
        Button::new()
            .asks("purchase.bill")
            .label_when(waits_for_refund(), "환불 적기"),
    );
    s.button(MODEL, "stop", Button::new().danger());
    s.button(MODEL, "cancel", Button::new().danger());
    s.list(list());
    s.form(form());
}

fn is_asking() -> Domain {
    field("state").is_in(EDITABLE)
}

/// Not given yet, or something is still to come.
fn is_unfinished() -> Domain {
    field("state")
        .is_in(["draft", "sent", "to_approve"])
        .or(is_open())
}

fn is_coming() -> Domain {
    field("receipt_state").is_in(["pending", "partial"])
}

fn list() -> ListView {
    ListView::new(MODEL, "발주")
        .stage(STAGE)
        .columns(&["name", "partner_id", "summary"])
        .column(Column::new("date").hide_narrow())
        .column(Column::new("awaited").due_while(field("state").eq("confirmed")))
        .columns(&["state"])
        .column(Column::new("receipt_state").hide_narrow())
        .columns(&["invoice_state"])
        .column(Column::new("total").sum())
        .facet(Facet::new("open", "진행 중", is_unfinished()))
        .facet_each("state")
        .facet(Facet::new("coming", "받을 것", is_coming()).group("next"))
        .facet(Facet::new("late", "늦은 입고", is_late()).group("next"))
        .facet(Facet::new("to_bill", "청구서 대기", waits_for_bill()).group("next"))
        .facet(Facet::new("refund", "환불 대기", waits_for_refund()).group("next"))
        .facet(Facet::new("mine", "내 담당", field("user_id").eq(me())))
        .group_by(&["partner_id", "state", "user_id", "date:month"])
        .group_by(&["warehouse_id"])
        .selected(&["open"])
        .todo("late")
        .bulk("confirm")
        .bulk("approve")
        .bulk("bill")
        .board(
            BoardView::by("state")
                .title("partner_id")
                .second("summary")
                .amount("total")
                .note(&["name"])
                .badges(&["awaited"])
                .folded(&["confirmed", "cancelled"])
                .moves(Moves::each(&[
                    ("sent", "send"),
                    ("confirmed", "confirm"),
                    ("cancelled", "cancel"),
                ])),
        )
        .chart(ChartView::bar("date:month").sum("book_untaxed"))
        .new_button("새 발주")
        .empty("발주가 없습니다. 새 발주를 만들거나 모자란 상품에서 시작하십시오.")
}

/// Others can change the sections `main`, `more`, the table `line_ids` and the totals.
fn form() -> FormView {
    let is_alive = field("state").is_in(["draft", "sent", "confirmed"]);
    let is_fixed = is_asking().negate();
    let is_confirmed = field("state").eq("confirmed");
    FormView::new(MODEL)
        .track("state", &["cancelled"])
        .may_skip(&["sent", "to_approve"])
        .edit_first_when(is_asking().and(field("line_ids").is_empty()))
        .amount("합계", "total")
        .date("date")
        .facts(&["partner_id", "expected", "receipt_state", "invoice_state"])
        .next("approve")
        .next_when("confirm", is_asking())
        .next_when("receive", is_coming())
        .next_when("bill", is_owed().and(is_coming().negate()))
        .warning(
            Tone::Warn,
            "승인 한도를 넘는 발주입니다. 구매 관리자가 승인하면 발주합니다.",
            field("state").eq("to_approve"),
        )
        .warning(
            Tone::Warn,
            "입고 예정일이 지났습니다. 공급처에 확인하고 날짜를 고쳐 주십시오.",
            is_late(),
        )
        .warning(
            Tone::Info,
            "청구한 뒤에 돌려보낸 물건이 있습니다. 공급처에서 환불을 받으십시오.",
            waits_for_refund(),
        )
        .locked_when(is_alive.negate())
        .step(Step::this("order", "발주"))
        .step(
            Step::new("receipt", "입고", "transfer_ids")
                .hint("발주하면 생깁니다.")
                .done_when(field("state").eq("done")),
        )
        .step(
            Step::new("bill", "청구서", "line_ids.bill_item_ids.item_of")
                .hint("받은 만큼 적습니다.")
                .done_when(field("state").eq("posted")),
        )
        .step(
            Step::new(
                "payment",
                "지급",
                "line_ids.bill_item_ids.item_of.line_ids.credit_match_ids.debit_move_id.payment_id",
            )
            .hint("전기한 청구서로 지급합니다."),
        )
        .section(
            Section::new("main", "발주 정보")
                .item(Item::new("partner_id").readonly_when(is_fixed.clone()))
                .fields(&["vendor_ref"])
                .item(Item::new("date").readonly_when(is_fixed.clone()))
                .item(Item::new("ordered_date").when(field("ordered_date").is_set()))
                .item(Item::new("due").placeholder("공급처 납기대로"))
                .item(Item::new("warehouse_id").readonly_when(is_fixed.clone()))
                .item(Item::new("currency_id").readonly_when(is_fixed.clone()))
                .item(Item::new("rate").when(field("is_foreign").eq(true)))
                .fields(&["term_id"]),
        )
        .lines(
            Lines::new("line_ids", "품목")
                .column(
                    LineField::new("product_id")
                        .wide()
                        .readonly_when(field("state").eq("confirmed").and(field("id").is_set())),
                )
                .columns(&["name"])
                .column(LineField::new("quantity").narrow())
                .column(
                    LineField::new("unit_id")
                        .readonly_when(field("state").eq("confirmed").and(field("id").is_set())),
                )
                .columns(&["unit_price"])
                .column(LineField::new("discount").narrow().hide_zero())
                .columns(&["tax_ids"])
                .column(LineField::new("basis").narrow().internal())
                .column(progress("received").internal())
                .column(progress("billed").internal())
                .column(progress("billed_amount").internal())
                .columns(&["untaxed"])
                .sections("kind", "name")
                .sequence("sequence")
                .empty("품목이 없습니다. 살 상품을 골라 줄을 더하십시오."),
        )
        .totals(
            Totals::new()
                .row("공급가액", "untaxed")
                .row("세액", "tax")
                .total("합계", "total")
                .due_when("청구받을 금액", "to_bill", waits_for_bill()),
        )
        .section(
            Section::new("more", "그 밖")
                .fields(&["user_id"])
                .item(Item::new("origin").internal())
                .item(Item::new("company_id").internal())
                .item(
                    Item::new("book_total")
                        .internal()
                        .when(is_confirmed.and(field("is_foreign").eq(true))),
                )
                .item(Item::new("note").wide()),
        )
}

/// Nothing arrives before the order is given.
fn progress(quantity: &str) -> LineField {
    let column = LineField::new(quantity).narrow().readonly().hide_zero();
    column.when(field("state").eq("confirmed"))
}

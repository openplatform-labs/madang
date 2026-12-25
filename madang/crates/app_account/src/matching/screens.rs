use super::{MODEL, dialog};
use crate::entry::MODEL as MOVE;
use crate::{READER, STAGE};
use mkernel::{Domain, field};
use mui::*;

const PAID: &str = "지급·환불과 맞추기";
const INVOICES: &str = "송장과 맞추기";
const BILLS: &str = "청구서와 맞추기";

fn is(kind: &str) -> Domain {
    field("kind").eq(kind)
}

pub(crate) fn screens(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "맞춤 내역")
            .stage(STAGE)
            .groups(&[READER])
            .columns(&["date", "partner_id", "debit_move_id", "credit_move_id"])
            .columns(&["amount_currency"])
            .column(Column::new("amount").sum().hide_narrow())
            .column(Column::new("exchange_move_id").hide_narrow())
            .facet(Facet::new(
                "exchange",
                "환차 있음",
                field("exchange_move_id").is_set(),
            ))
            .only(field("is_exchange").eq(false))
            .group_by(&["partner_id", "date:month"])
            .no_new_button()
            .not_searched()
            .empty("맞춘 내역이 없습니다. 수금이나 지급을 전기하면 생깁니다."),
    );
    let is_foreign = field("debit_move_id.is_foreign").eq(true);
    let is_foreign = is_foreign.or(field("credit_move_id.is_foreign").eq(true));
    let has_exchange = field("exchange_move_id").is_set();
    s.form(
        FormView::new(MODEL)
            .no_create()
            .no_copy()
            .no_delete()
            .facts(&["partner_id", "date"])
            .section(
                Section::new("main", "맞춘 전표")
                    .fields(&["debit_move_id", "credit_move_id"])
                    .fields(&["account_id", "amount_currency"])
                    .item(Item::new("amount").when(is_foreign.or(has_exchange.clone())))
                    .item(Item::new("exchange_move_id").when(has_exchange)),
            ),
    );
    s.dialog(
        DialogView::new("account.match", "입금·환불과 맞추기", MOVE)
            .title_when(is("purchase_bill"), PAID)
            .title_when(is("sale_refund"), INVOICES)
            .title_when(is("purchase_refund"), BILLS)
            .note("오래된 것부터 채웠습니다. 맞추지 않을 줄은 금액을 0으로 두십시오.")
            .param(Param::table(
                "rows",
                "맞출 내역",
                vec![
                    Param::text("document", "전표"),
                    Param::number("amount", "맞출 금액", 4),
                ],
            ))
            .prefill(dialog::start)
            .run("match", "맞추기"),
    );
    s.dialog(undo_dialog("account.unmatch", MOVE).prefill(dialog::start_undo));
    s.button(
        MOVE,
        "match",
        Button::new()
            .asks("account.match")
            .label_when(is("purchase_bill"), PAID)
            .label_when(is("sale_refund"), INVOICES)
            .label_when(is("purchase_refund"), BILLS),
    );
    s.button(MOVE, "unmatch", Button::new().asks("account.unmatch"));
}

/// For an entry, and for the payment that wrote one.
pub(crate) fn undo_dialog(key: &str, model: &str) -> DialogView {
    DialogView::new(key, "맞춤 풀기", model)
        .note("풀린 금액은 다시 미결로 남고, 전표는 초안으로 돌릴 수 있게 됩니다. 환차 전표가 있으면 되돌리는 전표가 생깁니다.")
        .param(Param::table(
            "rows",
            "맞춘 내역",
            vec![
                Param::text("document", "전표"),
                Param::check("undo", "풀기"),
            ],
        ))
        .run("unmatch", "풀기")
}

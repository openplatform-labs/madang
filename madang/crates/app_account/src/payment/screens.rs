use super::{MODEL, is_matched, start_unmatch};
use crate::matching;
use crate::{READER, STAGE};
use mkernel::field;
use mui::*;

pub(crate) fn screens(s: &mut Screens) {
    s.tones(MODEL, "state", &[("posted", Tone::Good)]);
    let is_open = field("state").eq("posted").and(field("unmatched").ne(0));
    s.list(
        ListView::new(MODEL, "수금·지급")
            .stage(STAGE)
            .groups(&[READER])
            .columns(&["date", "label", "partner_id", "direction"])
            .column(Column::new("journal_id").hide_narrow())
            .column(Column::new("memo").hide_narrow())
            .columns(&["state"])
            .column(Column::new("amount").sum())
            .column(Column::new("unmatched").sum().hide_zero().hide_narrow())
            .facet_each("direction")
            .facet_each("state")
            .facet(Facet::new("unmatched", "맞추지 않음", is_open.clone()))
            .group_by(&["partner_id", "journal_id", "date:month", "direction"])
            .bulk("post")
            .bulk("settle")
            .chart(
                ChartView::bar("date:month")
                    .sum("book_amount")
                    .series("direction"),
            )
            .new_button("새 수금·지급")
            .empty("수금과 지급이 없습니다. 송장에서 바로 적을 수도 있습니다."),
    );
    let is_foreign = field("is_foreign").eq(true);
    let is_written_off = field("write_off").ne(0);
    let is_draft = field("state").eq("draft");
    s.form(
        FormView::new(MODEL)
            .kind("direction")
            .track("state", &["cancelled", "reversed"])
            .amount("금액", "amount")
            .facts(&["partner_id", "date", "journal_id"])
            .fact_when("move_id", field("move_id").is_set())
            .next("post")
            .next("settle")
            .hide_when("reset", is_matched())
            .locked_when(field("state").ne("draft"))
            .section(
                Section::new("main", "수금·지급")
                    .fields(&["direction", "partner_id", "date", "journal_id"])
                    .fields(&["amount", "currency_id"])
                    .item(Item::new("book_amount").when(is_foreign))
                    .item(Item::new("memo").wide()),
            )
            .section(
                Section::new("settle", "정리")
                    .item(Item::new("document_ids").label("대상 문서").wide())
                    .item(Item::new("role").when(is_draft.clone()))
                    .item(Item::new("write_off").when(is_draft.or(is_written_off.clone())))
                    .item(Item::new("write_off_account_id").when(is_written_off))
                    .item(Item::new("unmatched").when(is_open)),
            )
            .section(Section::new("more", "그 밖").fields(&["company_id"])),
    );
    s.button(MODEL, "cancel", Button::new().danger());
    let dialog = "account.payment.unmatch";
    s.dialog(matching::undo_dialog(dialog, MODEL).prefill(start_unmatch));
    s.button(MODEL, "unmatch", Button::new().asks(dialog));
}

use super::MODEL;
use crate::SETUP;
use mui::*;

pub(crate) fn screens(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "회계 설정")
            .stage(SETUP)
            .columns(&["name", "lock_date", "hard_lock_date"])
            .column(Column::new("tax_rounding").hide_narrow())
            .no_new_button(),
    );
    s.form(
        FormView::new(MODEL)
            .no_create()
            .no_copy()
            .no_delete()
            .facts(&["lock_date", "hard_lock_date"])
            .section(
                Section::new("close", "마감")
                    .note("마감한 기간에는 전기하거나 되돌릴 수 없습니다. 확정 마감일은 되돌릴 수 없습니다.")
                    .fields(&["lock_date", "hard_lock_date", "fiscal_month"]),
            )
            .section(Section::new("tax", "세금").fields(&[
                "tax_rounding",
                "sale_tax_ids",
                "purchase_tax_ids",
                "sale_tax_abroad_ids",
                "purchase_tax_abroad_ids",
            ]))
            .section(Section::new("accounts", "기본 계정").fields(&[
                "receivable_id",
                "payable_id",
                "revenue_id",
                "expense_id",
                "gain_id",
                "loss_id",
                "fee_id",
            ]))
            .section(
                Section::new("journals", "분개장")
                    .fields(&["general_journal_id", "exchange_journal_id"]),
            ),
    );
}

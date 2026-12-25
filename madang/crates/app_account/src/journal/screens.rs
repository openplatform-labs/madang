use super::MODEL;
use crate::SETUP;
use mkernel::field;
use mui::*;

pub(crate) fn screens(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "분개장")
            .stage(SETUP)
            .columns(&["name", "type", "code", "refund_code", "restart"])
            .column(Column::new("account_id").hide_narrow())
            .column(Column::new("company_id").hide_narrow())
            .facet_each("type")
            .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
            .new_button("새 분개장"),
    );
    let trades = field("type").is_in(["sale", "purchase"]);
    s.form(
        FormView::new(MODEL)
            .facts(&["type", "code", "account_id"])
            .section(
                Section::new("main", "분개장")
                    .fields(&["name", "type", "account_id"])
                    .item(Item::new("currency_id").when(field("type").is_in(["bank", "cash"])))
                    .fields(&["company_id", "sequence"]),
            )
            .section(
                Section::new("numbers", "번호")
                    .note("번호는 전기할 때 하나씩 붙고 비지 않습니다.")
                    .item(Item::new("code").placeholder("SI"))
                    .item(Item::new("refund_code").when(trades))
                    .fields(&["restart"]),
            ),
    );
}

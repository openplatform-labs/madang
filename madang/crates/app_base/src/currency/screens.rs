use super::{MODEL, RATES};
use crate::rail::{COMPANY, PRICES};
use mkernel::field;
use mui::*;

/// Which currencies there are is for the administrator to say, and what they are worth for who keeps the books.
pub(crate) fn screens(s: &mut Screens) {
    s.list(
        ListView::new(RATES, "환율")
            .stage(PRICES)
            .columns(&["date", "currency_id", "units", "value"])
            .new_button("새 환율"),
    );
    s.form(
        FormView::new(RATES)
            .title("currency_id")
            .section(Section::new("main", "환율").fields(&[
                "currency_id",
                "date",
                "units",
                "value",
            ])),
    );
}

pub(crate) fn admin(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "통화")
            .stage(COMPANY)
            .columns(&["name", "full_name", "symbol", "rounding", "rate_text"])
            .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
            .new_button("새 통화"),
    );
    s.form(
        FormView::new(MODEL)
            .no_links()
            .facts(&["full_name", "rate_text"])
            .section(
                Section::new("main", "통화")
                    .fields(&["name", "full_name", "symbol", "rounding"])
                    .fields(&["quote_units"]),
            )
            .lines(
                Lines::new("rate_ids", "환율")
                    .columns(&["date", "units", "value"])
                    .empty("환율이 없습니다. 회사 통화가 아니면 거래하기 전에 적어 주십시오."),
            ),
    );
}

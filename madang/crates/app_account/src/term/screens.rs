use super::MODEL;
use crate::{READER, SETUP};
use mkernel::field;
use mui::*;

pub(crate) fn screens(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "결제 조건")
            .stage(SETUP)
            .groups(&[READER])
            .columns(&["name", "summary"])
            .facet(Facet::new("archived", "보관됨", field("active").eq(false)))
            .new_button("새 결제 조건"),
    );
    let on_a_day = field("due").eq("next_month_day");
    s.form(
        FormView::new(MODEL)
            .facts(&["summary"])
            .section(Section::new("main", "결제 조건").fields(&["name", "sequence"]))
            .lines(
                Lines::new("line_ids", "나누기")
                    .columns(&["portion", "value"])
                    .column(LineField::new("due").wide())
                    .column(LineField::new("days").narrow())
                    .column(
                        LineField::new("day")
                            .narrow()
                            .hide_zero()
                            .readonly_when(on_a_day.negate()),
                    )
                    .sequence("sequence")
                    .empty(
                        "비율을 모두 더하면 100%가 되어야 합니다. 마지막 줄이 나머지를 받습니다.",
                    ),
            ),
    );
}

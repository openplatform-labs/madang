//! The hours, and what an hour of each grade is worth.

use super::{SETUP, STAGE};
use crate::time::{GRADE, MODEL};
use crate::{MANAGER, OWNER, USER};
use mkernel::{field, me};
use mui::*;

pub(super) fn screens(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "투입 시간")
            .stage(STAGE)
            .groups(&[USER])
            .columns(&["date", "job_id", "element_id", "user_id"])
            .column(Column::new("grade_id").hide_narrow())
            .column(Column::new("hours"))
            .column(Column::new("cost").sum())
            .column(Column::new("note").hide_narrow())
            .facet(Facet::new("mine", "내 시간", field("user_id").eq(me())))
            .facet(Facet::new(
                "nameless",
                "이름 없는 인원",
                field("user_id").is_empty(),
            ))
            .group_by(&["job_id", "user_id", "date:week", "date:month"])
            .new_button("시간 적기")
            .empty("적은 시간이 없습니다."),
    );
    s.form(
        FormView::new(MODEL)
            .title("element_id")
            .date("date")
            .facts(&["job_id", "user_id", "hours"])
            .section(
                Section::new("main", "투입 시간")
                    .item(Item::new("element_id").once().wide())
                    .fields(&["date", "hours"])
                    .item(Item::new("user_id").groups(&[OWNER]))
                    .item(Item::new("grade_id").groups(&[OWNER]))
                    .item(Item::new("note").wide()),
            )
            .section(
                Section::new("cost", "투입 노무")
                    .groups(&[OWNER])
                    .note("직급의 표준 단가로 셈한 것이고 장부에는 없습니다.")
                    .fields(&["rate", "cost"]),
            ),
    );
    s.list(
        ListView::new(GRADE, "직급과 표준 단가")
            .stage(SETUP)
            .groups(&[MANAGER])
            .columns(&["name", "sequence"])
            .new_button("새 직급")
            .empty("직급이 없습니다. 투입 시간을 돈으로 보려면 직급과 단가를 정하십시오."),
    );
    s.form(
        FormView::new(GRADE)
            .section(
                Section::new("main", "직급")
                    .fields(&["name", "sequence", "active", "company_id"])
                    .item(Item::new("user_ids").wide()),
            )
            .lines(
                Lines::new("rate_ids", "표준 단가")
                    .columns(&["date", "amount"])
                    .empty("단가가 없습니다. 이 직급의 시간은 적을 수 없습니다."),
            ),
    );
}

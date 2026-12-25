//! The screens of the repairs, and what they add to those of the rental.

use mkernel::*;
use mui::*;

pub fn screens(s: &mut Screens) {
    s.list(
        ListView::new("repair.job", "수리")
            .stage("rental")
            .columns(&["item_id", "note", "is_open"])
            .facet(Facet::new("open", "진행 중", field("is_open").eq(true)))
            .todo("open"),
    );
    s.form(
        FormView::new("repair.job")
            .title("item_id")
            .section(Section::new("main", "수리").fields(&["item_id", "is_open", "note"])),
    );

    s.change_list("rental.item", |list| {
        list.after("name").column(Column::new("is_broken"))
    });
    s.change_form("rental.item", |form| {
        form.after("main").lines(
            Lines::new("job_ids", "수리 이력")
                .columns(&["note", "is_open"])
                .readonly(),
        )
    });
    s.change_form("rental.loan", |form| {
        form.after("loan")
            .step(Step::new("repair", "점검", "line_ids.item_id.job_ids").hint("반납 뒤에 점검"))
    });
}

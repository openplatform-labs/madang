//! How the documents are numbered.

use crate::SYSTEM;
use crate::rail::COMPANY;
use mbase::Res;
use mkernel::{Builder, Tx, field, text};
use mui::*;

const MODEL: &str = "ir.sequence";

/// A pattern such as `S{yy}{month}-` says little to somebody who only wants to know what the next order is called.
pub(super) fn register(b: &mut Builder) -> Res<()> {
    let from = ["prefix", "padding", "next", "yearly", "year_ids.next"];
    b.extend(MODEL)
        .field("sample", text("다음 문서").compute(sample, &from))
        .done()
}

fn sample(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let today = tx.today();
    for id in ids {
        // While somebody types, the pattern may make no sense yet. Saving says so.
        let number = tx.coming_number(*id, today).unwrap_or_default();
        tx.assign(MODEL, *id, "sample", number)?;
    }
    Ok(())
}

pub(super) fn screens(s: &mut Screens) {
    s.list(
        ListView::new(MODEL, "번호 규칙")
            .stage(COMPANY)
            .groups(&[SYSTEM])
            .columns(&["name", "sample", "prefix", "yearly", "company_id"])
            .no_new_button(),
    );
    let is_yearly = field("yearly").eq(true);
    s.form(
        FormView::new(MODEL)
            .facts(&["sample"])
            .section(
                Section::new("main", "번호 규칙")
                    .fields(&["name", "prefix", "padding", "yearly"])
                    .item(Item::new("next").when(field("yearly").ne(true)))
                    .fields(&["company_id"])
                    .item(Item::new("code").once()),
            )
            .lines(
                Lines::new("year_ids", "연도별 번호")
                    .when(is_yearly)
                    .columns(&["year", "next"])
                    .empty("올해 첫 문서를 만들면 여기에 남습니다."),
            )
            .no_delete(),
    );
}

//! The chances of a partner, on its form.

use crate::{OWN, lead};
use app_base::partner::{MODEL, may_buy};
use mbase::{Error, Res};
use mkernel::*;
use mui::*;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .field(
            "lead_ids",
            one2many("기회", lead::MODEL, "commercial_id").groups(&[OWN]),
        )
        .on_delete(keep_used)
        .done()
}

/// A partner with chances stays. `on_delete_restrict` on the chance would do the same, but its message says that it is
/// a chance, also to those who must not know of it.
fn keep_used(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let used = field("partner_id")
            .eq(*id)
            .or(field("commercial_id").eq(*id));
        if tx.count(lead::MODEL, used)? > 0 {
            let name = tx.label(MODEL, *id)?;
            return Err(Error::Invalid(format!(
                "'{name}'을(를) 쓰는 문서가 있어 삭제할 수 없습니다. 대신 보관하십시오."
            )));
        }
    }
    Ok(())
}

pub(crate) fn screens(s: &mut Screens) {
    s.change_form(MODEL, |form| {
        form.after("child_ids")
            .lines(
                Lines::new("lead_ids", "기회")
                    .columns(&["name", "column_id", "expected_revenue"])
                    .columns(&["next_text", "user_id"])
                    .readonly()
                    .when(may_buy())
                    .groups(&[OWN])
                    .empty("기회가 없습니다. 회사의 기회는 대표 거래처에 모입니다."),
            )
            .related(Related::new("leads", "기회", lead::MODEL, "commercial_id"))
    });
}

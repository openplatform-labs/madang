//! What entries ask of their currencies, and the rates, which the accountants note.

use crate::{USER, entry, refuse};
use app_base::currency::{MODEL, RATES};
use mbase::Res;
use mkernel::*;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .on_change(&["rounding"], keep_rounding)
        .done()?;
    b.extend(RATES).permit(USER, "crud", Domain::All).done()
}

/// Amounts that are booked and those computed anew from their documents would no longer agree.
fn keep_rounding(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let used = field("currency_id")
        .is_in(ids.to_vec())
        .or(field("company_id.currency_id").is_in(ids.to_vec()));
    if tx.count(entry::LINE, used.and(field("state").eq("posted")))? > 0 {
        return Err(refuse(
            "전기된 전표가 있는 통화의 '반올림 단위'는 바꿀 수 없습니다.",
        ));
    }
    Ok(())
}

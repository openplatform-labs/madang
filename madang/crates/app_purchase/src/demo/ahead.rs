//! What somebody has to decide.

use super::{ago, draft};
use crate::order::{self, steps};
use mbase::Res;
use mkernel::*;

pub(super) fn build(tx: &mut Tx) -> Res<()> {
    let coming = draft(tx, 4, "DV05", "HX-Q881", &[("DEV-LA", 10)])?;
    let date = ago(tx, 4)?;
    steps::confirm(tx, coming, date)?;
    let asked = draft(tx, 3, "DV02", "", &[("FIL-ST", 50), ("FIL-SP", 200)])?;
    tx.run_action(order::MODEL, "send", &[asked], &Vals::new())?;
    // More than the buyer may order alone.
    let big = draft(tx, 1, "DV04", "PB-Q306", &[("DEV-LM", 20)])?;
    tx.set(order::MODEL, big, "state", "to_approve")?;
    let reason = tx.post(
        order::MODEL,
        big,
        "연말 행사용으로 고객 두 곳이 문의했습니다. 납기가 한 달이라 미리 주문하려고 합니다.",
    )?;
    let buyer = tx.link(order::MODEL, big, "user_id")?;
    tx.write("mail.log", &[reason], vals! { "user_id" => buyer })?;
    draft(tx, 0, "DV01", "", &[("PAP-A4-80", 8)])?;
    Ok(())
}

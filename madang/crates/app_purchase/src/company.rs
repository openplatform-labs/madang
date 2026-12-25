//! How much a company lets its people order without asking.

use crate::{MANAGER, refuse};
use app_base::company::MODEL;
use mbase::{Dec, Res};
use mkernel::*;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .field(
            "purchase_limit",
            money("발주 승인 한도", "currency_id").tracked().help(
                "합계가 이 금액을 넘는 발주는 구매 관리자가 승인해야 합니다. 0이면 승인 없이 발주합니다.",
            ),
        )
        .constraint(&["purchase_limit"], check_limit)
        .done()
}

/// Whether the user may order for this much, in the currency of the company, without asking.
pub fn may_order(tx: &mut Tx, company: i64, total: Dec) -> Res<bool> {
    let limit = tx.sudo(|tx| tx.dec(MODEL, company, "purchase_limit"))?;
    Ok(limit.is_zero() || total <= limit || tx.has_group(MANAGER)?)
}

fn check_limit(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.dec(MODEL, *id, "purchase_limit")?.is_negative() {
            return Err(refuse("'발주 승인 한도'는 0보다 작을 수 없습니다."));
        }
    }
    Ok(())
}

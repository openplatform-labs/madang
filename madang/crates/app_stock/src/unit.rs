//! What the stock asks of the units that it is counted in.

use crate::{moves, refuse};
use app_base::unit::MODEL;
use mbase::{Res, Round};
use mkernel::*;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(MODEL).on_change(&["step"], keep_quantities).done()
}

/// Quantities that are computed anew would no longer agree with those that were moved. So a step may only become finer.
fn keep_quantities(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let step = tx.dec(MODEL, *id, "step")?;
        for (unit, quantity) in [
            ("unit_id", "quantity"),
            ("product_unit_id", "needed"),
            ("product_unit_id", "done"),
        ] {
            let noted = Query::new(field(unit).eq(*id)).archived();
            for row in tx.page(moves::MODEL, &noted)? {
                let noted = tx.dec(moves::MODEL, row, quantity)?;
                if noted.round_step(step, Round::HalfUp)? != noted {
                    return Err(refuse(&format!(
                        "수량이 {noted}인 입출고가 있어 '반올림 단위'를 이 값으로 바꿀 수 없습니다. 더 작은 값을 적어 주십시오."
                    )));
                }
            }
        }
    }
    Ok(())
}

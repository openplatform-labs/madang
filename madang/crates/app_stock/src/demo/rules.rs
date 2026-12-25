//! Rules that say when to buy again. Some of them ask for it today.

use super::warehouse;
use crate::reorder;
use app_base::demo;
use mbase::Res;
use mkernel::*;

/// Code, minimum, maximum, multiple.
const RULES: &[(&str, i64, i64, i64)] = &[
    ("PAP-A4-75", 100, 300, 5),
    ("PAP-A4-80", 40, 120, 5),
    ("PAP-A3-75", 10, 40, 5),
    ("PAP-LBL-21", 20, 60, 10),
    ("PEN-HB", 144, 480, 12),
    ("PEN-GEL-BK-05", 120, 360, 12),
    ("PCK-BX-S", 200, 600, 50),
    ("PCK-BX-M", 150, 400, 50),
    ("PCK-BX-L", 100, 250, 50),
    ("PCK-TP-C", 80, 240, 40),
    ("PCK-LBL", 20, 60, 10),
    ("DEV-LM", 3, 8, 0),
];

pub(super) fn build(tx: &mut Tx) -> Res<()> {
    let company = tx.xid("base.company")?;
    let own = warehouse::of_company(tx, company)?;
    for (code, min, max, multiple) in RULES {
        let vals = vals! {
            "product_id" => demo::product(tx, code)?,
            "warehouse_id" => own,
            "min" => *min,
            "max" => *max,
            "multiple" => *multiple,
        };
        tx.create(reorder::MODEL, vals)?;
    }
    Ok(())
}

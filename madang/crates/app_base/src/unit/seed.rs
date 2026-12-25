use super::MODEL;
use mbase::{Dec, Res};
use mkernel::*;

/// Key, name, key of the base unit, size, per, smallest quantity.
const UNITS: &[(&str, &str, &str, i64, i64, &str)] = &[
    ("piece", "개", "", 1, 1, "1"),
    ("pair", "켤레", "piece", 2, 1, "1"),
    ("dozen", "다스", "piece", 12, 1, "1"),
    ("set", "세트", "", 1, 1, "1"),
    ("box", "박스", "", 1, 1, "1"),
    ("roll", "롤", "", 1, 1, "1"),
    ("sheet", "장", "", 1, 1, "1"),
    ("ream", "권(500장)", "sheet", 500, 1, "1"),
    ("kg", "kg", "", 1, 1, "0.001"),
    ("g", "g", "kg", 1, 1000, "0.01"),
    ("t", "t", "kg", 1000, 1, "0.001"),
    ("m", "m", "", 1, 1, "0.01"),
    ("cm", "cm", "m", 1, 100, "0.1"),
    ("mm", "mm", "m", 1, 1000, "1"),
    ("m2", "㎡", "", 1, 1, "0.01"),
    ("l", "L", "", 1, 1, "0.001"),
    ("ml", "mL", "l", 1, 1000, "1"),
    ("hour", "시간", "", 1, 1, "0.01"),
    ("minute", "분", "hour", 1, 60, "1"),
    ("day", "일(8시간)", "hour", 8, 1, "0.01"),
    ("month", "개월", "", 1, 1, "1"),
    ("time", "회", "", 1, 1, "1"),
];

/// A pack of 6, 12 or 24 depends on the product, so a unit such as "박스(12개)" is made when it is needed. The plain box
/// stands for goods that are only counted in boxes.
pub(super) fn seed(tx: &mut Tx) -> Res<()> {
    for (key, name, root, size, per, step) in UNITS {
        let mut vals = vals! {
            "name" => *name,
            "size" => *size,
            "per" => *per,
            "step" => Dec::parse(step)?,
        };
        if !root.is_empty() {
            vals.put("root_id", tx.xid(&format!("base.unit/{root}"))?);
        }
        tx.seed(&format!("base.unit/{key}"), MODEL, vals)?;
    }
    Ok(())
}

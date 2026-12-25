//! From which invoices the items of a refund are that somebody makes without choosing an invoice.

use super::{in_unit, left_of};
use crate::entry::LINE;
use crate::entry::kind::Kind;
use mbase::{Dec, Res};
use mkernel::*;

/// Shares a quantity in this unit among the posted items whose field `by` is `line`, the latest first. What is on none
/// of them has no item.
pub(crate) fn sources(
    tx: &mut Tx,
    by: &str,
    line: i64,
    quantity: Dec,
    unit: Option<i64>,
) -> Res<Vec<(Option<i64>, Dec)>> {
    let mut parts = Vec::new();
    let mut rest = quantity;
    let posted = field(by)
        .eq(line)
        .and(field("kind").eq("item"))
        .and(field("state").eq("posted"));
    for item in tx.page(LINE, &Query::new(posted).order("id desc"))? {
        if !rest.is_positive() {
            break;
        }
        let kind = Kind::from_code(&tx.text(LINE, item, "move_kind")?);
        if kind.is_none_or(|kind| kind.is_refund()) {
            continue;
        }
        let own = tx.link(LINE, item, "unit_id")?;
        let left = left_of(tx, item)?;
        let left = in_unit(tx, left, own, unit)?.round_digits(4)?;
        let part = left.min(rest);
        if part.is_positive() {
            parts.push((Some(item), part));
            rest = rest.sub(part)?;
        }
    }
    if rest.is_positive() {
        parts.push((None, rest));
    }
    Ok(parts)
}

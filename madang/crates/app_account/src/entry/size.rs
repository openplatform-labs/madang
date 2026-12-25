//! No entry is so large that the pages and reports of others can't add it up any more.

use super::kind::Kind;
use super::{LINE, MODEL};
use app_base::limit;
use mbase::Res;
use mkernel::*;
use std::collections::BTreeSet;

pub(super) const OF_DOCUMENTS: &[&str] = &["untaxed", "total", "book_total", "gap"];
const OF_LINES: &[&str] = &["untaxed", "total", "debit", "credit", "amount_currency"];

/// What `check_lines` looks at.
pub(super) const OF_ITEMS: &[&str] = &[
    "quantity",
    "unit_price",
    "untaxed",
    "total",
    "debit",
    "credit",
    "amount_currency",
];

pub(super) fn check(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if has_large(tx, MODEL, *id, OF_DOCUMENTS)? && !is_given(tx, *id)? {
            limit::check_sums(tx, MODEL, *id, OF_DOCUMENTS)?;
        }
    }
    Ok(())
}

pub(super) fn check_lines(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let typed = [("quantity", "수량"), ("unit_price", "단가")];
    for id in ids {
        if !has_large(tx, LINE, *id, OF_ITEMS)? {
            continue;
        }
        if let Some(entry) = tx.link(LINE, *id, "move_id")?
            && !is_given(tx, entry)?
        {
            limit::check(tx, LINE, *id, &typed)?;
            limit::check_sums(tx, LINE, *id, OF_LINES)?;
        }
    }
    Ok(())
}

fn has_large(tx: &mut Tx, model: &str, id: i64, names: &[&str]) -> Res<bool> {
    for name in names {
        if limit::is_large(tx.dec(model, id, name)?)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether nobody types these amounts any more: they follow from the stock as a whole, the entry is given up, or it
/// takes back one that is older than this rule.
fn is_given(tx: &mut Tx, id: i64) -> Res<bool> {
    if tx.flag(MODEL, id, "is_automatic")? || tx.text(MODEL, id, "state")? == "cancelled" {
        return Ok(true);
    }
    let mut taken_back = BTreeSet::new();
    taken_back.extend(tx.link(MODEL, id, "reversed_id")?);
    // The refund of an order names only the items.
    if Kind::of(tx, id)?.is_refund() {
        taken_back.extend(tx.links(MODEL, id, "item_ids.refund_of.item_of")?);
    }
    for first in taken_back {
        if has_large(tx, MODEL, first, OF_DOCUMENTS)? {
            return Ok(true);
        }
        for line in tx.links(MODEL, first, "line_ids")? {
            if has_large(tx, LINE, line, OF_ITEMS)? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

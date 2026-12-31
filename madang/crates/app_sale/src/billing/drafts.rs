//! What a cancelled order leaves behind in the books.

use super::entries::signed;
use crate::{deposit, line, order};
use app_account::entry;
use mbase::{Dec, Error, Res};
use mkernel::*;
use std::collections::{BTreeMap, BTreeSet};

/// Whether something of the order is in the books and not refunded.
pub(crate) fn has_posted(tx: &mut Tx, order: i64) -> Res<bool> {
    let mut lines: BTreeMap<i64, Dec> = BTreeMap::new();
    let mut deposits: BTreeMap<i64, Dec> = BTreeMap::new();
    let posted = field("sale_order_id")
        .eq(order)
        .and(field("state").eq("posted"));
    for item in tx.search(entry::LINE, posted)? {
        if let Some(line) = tx.link(entry::LINE, item, "sale_line_id")? {
            let sum = lines.entry(line).or_insert(Dec::ZERO);
            *sum = sum.add(super::much_of(tx, item, line)?)?;
        }
        if let Some(deposit) = tx.link(entry::LINE, item, "sale_deposit_id")? {
            let sum = deposits.entry(deposit).or_insert(Dec::ZERO);
            *sum = sum.add(signed(tx, item, "sale_deposit_amount")?)?;
        }
    }
    Ok(lines
        .values()
        .chain(deposits.values())
        .any(|sum| !sum.is_zero()))
}

/// Cancels the drafts that were made for the order.
pub(crate) fn drop_drafts(tx: &mut Tx, order: i64) -> Res<()> {
    let drafts = field("sale_order_ids")
        .eq(order)
        .and(field("state").eq("draft"));
    for id in tx.search(entry::MODEL, drafts)? {
        let mut others = BTreeSet::new();
        for own in tx.links(entry::MODEL, id, "sale_order_ids")? {
            if own != order {
                others.insert(tx.text(order::MODEL, own, "name")?);
            }
        }
        if !others.is_empty() {
            let label = tx.label(entry::MODEL, id)?;
            let others: Vec<String> = others.into_iter().collect();
            return Err(Error::Invalid(format!(
                "'{label}'에서 {}과(와) 함께 청구하고 있습니다. 그 송장을 먼저 취소하십시오.",
                others.join(", ")
            )));
        }
        tx.run_action(entry::MODEL, "cancel", &[id], &vals! {})?;
    }
    Ok(())
}

/// The down payments of an order that are not taken off yet, or that were taken off without being charged.
pub(super) fn open_deposits(tx: &mut Tx, order: i64) -> Res<Vec<(i64, Dec)>> {
    let mut found = Vec::new();
    for id in tx.links(order::MODEL, order, "deposit_ids")? {
        let open = tx.dec(deposit::MODEL, id, "open")?;
        if !open.is_zero() {
            found.push((id, open));
        }
    }
    Ok(found)
}

/// How much of each line is invoiced, as `Got` counts it, and how much it would be with `wants` on top.
pub(super) fn quantities(
    tx: &mut Tx,
    order: i64,
    wants: &[(i64, Dec)],
) -> Res<(BTreeMap<i64, Dec>, BTreeMap<i64, Dec>)> {
    let (mut now, mut after) = (BTreeMap::new(), BTreeMap::new());
    for id in order::items(tx, order)? {
        let invoiced = line::got(tx, id)?.invoiced;
        now.insert(id, invoiced);
        after.insert(id, invoiced);
    }
    for (id, more) in wants {
        let sum = after.entry(*id).or_insert(Dec::ZERO);
        *sum = sum.add(*more)?;
    }
    Ok((now, after))
}

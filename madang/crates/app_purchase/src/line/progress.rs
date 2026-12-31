//! How much of a line has come and is billed. All of it is counted in the unit of the product and only then told in that
//! of the line, so that nothing is lost on the way.

use super::{BY_AMOUNT, MODEL, is_by_amount, is_goods};
use crate::must;
use app_account::entry::{self, LINE};
use app_base::{product, unit};
use app_stock::moves;
use mbase::{Dec, Error, Res, Round};
use mkernel::*;

/// In the unit in which the product is counted.
pub(crate) struct Progress {
    /// What came and stayed.
    pub received: Dec,
    /// What is still expected.
    pub coming: Dec,
    /// On bills that aren't cancelled, also drafts, without what was refunded.
    pub billed: Dec,
    /// What the vendor may bill now. Below zero, it has billed too much.
    pub owed: Dec,
}

pub(super) fn basis(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let basis = if tx.link(MODEL, *id, "product_id")?.is_none() {
            Value::Null
        } else if is_goods(tx, *id)? {
            Value::from(tx.text(MODEL, *id, "product_id.purchase_basis")?.as_str())
        } else if tx.text(MODEL, *id, "product_id.purchase_basis")? == BY_AMOUNT {
            Value::from(BY_AMOUNT)
        } else {
            Value::from("ordered")
        };
        tx.assign(MODEL, *id, "basis", basis)?;
    }
    Ok(())
}

pub(super) fn needed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let quantity = tx.dec(MODEL, *id, "quantity")?;
        let needed = match (tx.link(MODEL, *id, "unit_id")?, own_unit(tx, *id)?) {
            (Some(unit), Some(own)) if unit::is_same_kind(tx, unit, own)? => {
                unit::convert(tx, quantity, unit, own, Round::HalfUp)?
            }
            _ => Dec::ZERO,
        };
        tx.assign(MODEL, *id, "needed", needed)?;
    }
    Ok(())
}

pub(super) fn warehouse(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let warehouse = tx.link(MODEL, *id, "order_id.warehouse_id")?;
        tx.assign(MODEL, *id, "warehouse_id", warehouse)?;
    }
    Ok(())
}

pub(super) fn own_unit(tx: &mut Tx, id: i64) -> Res<Option<i64>> {
    match tx.link(MODEL, id, "product_id")? {
        Some(product) => tx.link(product::MODEL, product, "unit_id"),
        None => Ok(None),
    }
}

/// A quantity in another unit, not rounded to the smallest quantity there.
pub(crate) fn exact(tx: &mut Tx, quantity: Dec, from: i64, to: i64) -> Res<Dec> {
    let (from, to) = (unit::of(tx, from)?, unit::of(tx, to)?);
    mcalc::unit::convert(quantity, &from, &to, Dec::from_raw(1)?, Round::HalfUp)
}

/// Nothing for a line that is billed by its amount.
pub(crate) fn progress(tx: &mut Tx, id: i64) -> Res<Progress> {
    let mut found = Progress {
        received: Dec::ZERO,
        coming: Dec::ZERO,
        billed: Dec::ZERO,
        owed: Dec::ZERO,
    };
    let Some(own) = own_unit(tx, id)? else {
        return Ok(found);
    };
    if is_by_amount(tx, id)? {
        return Ok(found);
    }
    for item in tx.links(MODEL, id, "move_ids")? {
        let is_in = tx.text(moves::MODEL, item, "source_id.kind")? == "supplier";
        let is_out = tx.text(moves::MODEL, item, "target_id.kind")? == "supplier";
        match tx.text(moves::MODEL, item, "state")?.as_str() {
            "cancelled" => {}
            "done" => {
                let done = tx.dec(moves::MODEL, item, "done")?;
                if is_in {
                    found.received = found.received.add(done)?;
                } else if is_out {
                    found.received = found.received.sub(done)?;
                }
            }
            _ if is_in => {
                let needed = tx.dec(moves::MODEL, item, "needed")?;
                found.coming = found.coming.add(needed)?;
            }
            _ => {}
        }
    }
    for item in tx.links(MODEL, id, "bill_item_ids")? {
        let quantity = billed(tx, item, own)?;
        found.billed = found.billed.add(quantity)?;
    }
    if tx.text(MODEL, id, "state")? == "confirmed" {
        let basis = match tx.text(MODEL, id, "basis")?.as_str() {
            "ordered" => tx.dec(MODEL, id, "needed")?,
            _ => found.received,
        };
        found.owed = basis.sub(found.billed)?;
    }
    Ok(found)
}

/// What an item of a bill says in this unit. A refund counts against it, and a cancelled bill doesn't count.
pub(crate) fn billed(tx: &mut Tx, item: i64, unit: i64) -> Res<Dec> {
    if !is_live(tx, item)? {
        return Ok(Dec::ZERO);
    }
    let quantity = tx.dec(LINE, item, "quantity")?;
    let from = must(tx.link(LINE, item, "unit_id")?, "단위")?;
    let quantity = unit::convert(tx, quantity, from, unit, Round::HalfUp)?;
    signed(tx, item, quantity)
}

/// Whether it is an item of a bill that isn't cancelled.
pub(super) fn is_live(tx: &mut Tx, item: i64) -> Res<bool> {
    Ok(tx.link(LINE, item, "item_of")?.is_some()
        && tx.text(LINE, item, "kind")? == "item"
        && tx.text(LINE, item, "item_of.state")? != "cancelled")
}

/// The other way round if the item is on a refund.
pub(super) fn signed(tx: &mut Tx, item: i64, figure: Dec) -> Res<Dec> {
    if tx.text(LINE, item, "item_of.kind")? == entry::Kind::PurchaseRefund.code() {
        figure.neg()
    } else {
        Ok(figure)
    }
}

/// The vendor gives back at most what it has billed.
pub(super) fn keep_refunds_below(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.dec(MODEL, *id, "billed")?.is_negative() {
            return Err(too_much_back(tx, *id)?);
        }
    }
    Ok(())
}

pub(super) fn too_much_back(tx: &mut Tx, id: i64) -> Res<Error> {
    let what = super::what(tx, id)?;
    Ok(Error::Invalid(format!(
        "'{what}'은(는) 청구받은 것보다 많이 환불받게 됩니다. 환불을 먼저 고치거나 취소하십시오."
    )))
}

/// As for the whole order, but only as long as something of this line is to come.
pub(super) fn awaited(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_awaited = match tx.text(MODEL, *id, "state")?.as_str() {
            "cancelled" => false,
            "confirmed" => tx.dec(MODEL, *id, "to_receive")?.is_positive(),
            _ => true,
        };
        let day = tx.date(MODEL, *id, "expected")?;
        tx.assign(MODEL, *id, "awaited", day.filter(|_| is_awaited))?;
    }
    Ok(())
}

pub(super) fn fill(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let found = progress(tx, *id)?;
        let units = own_unit(tx, *id)?.zip(tx.link(MODEL, *id, "unit_id")?);
        let told = [
            ("received", found.received),
            ("to_receive", found.coming),
            ("billed", found.billed),
            ("to_bill", found.owed),
        ];
        for (name, quantity) in told {
            let quantity = match units {
                Some((own, unit)) if !quantity.is_zero() => exact(tx, quantity, own, unit)?,
                _ => Dec::ZERO,
            };
            tx.assign(MODEL, *id, name, quantity)?;
        }
        tx.assign(MODEL, *id, "owed", found.owed)?;
    }
    Ok(())
}

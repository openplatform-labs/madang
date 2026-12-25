//! The places in the warehouse, and which goods carry numbers.

use crate::{location, warehouse};
use app_base::{demo, product};
use mbase::{Error, Res};
use mkernel::*;

pub(super) const PAPER: &str = "A 종이·필기구";
pub(super) const PACKING: &str = "B 포장재";
pub(super) const MACHINES: &str = "C 사무기기";
/// Where goods wait that came back or came today.
pub(super) const DOCK: &str = "D 검수 대기";

/// Every printer has a number of its own, for the guarantee. Labels lose their coating after a year, so one has to know
/// from which lot they are.
const TRACKED: [(&str, &str); 2] = [("DEV-LM", "serial"), ("PCK-LBL", "lot")];

pub(super) fn build(tx: &mut Tx) -> Res<()> {
    let company = tx.xid("base.company")?;
    let own = warehouse::of_company(tx, company)?;
    let stock = warehouse::stock(tx, own)?;
    for name in [PAPER, PACKING, MACHINES, DOCK] {
        let vals = vals! { "name" => name, "kind" => "internal", "parent_id" => stock };
        tx.create(location::MODEL, vals)?;
    }
    // The rule that such a change comes too late once there are goods runs at the end of an attempt, before there are any.
    tx.attempt(|tx| {
        for (code, tracking) in TRACKED {
            let product = demo::product(tx, code)?;
            tx.set(product::MODEL, product, "tracking", tracking)?;
        }
        Ok(())
    })
}

pub(super) fn shelf(tx: &mut Tx, name: &str) -> Res<i64> {
    let found = tx.find(location::MODEL, field("name").eq(name))?;
    found.ok_or_else(|| Error::Bug(format!("the demo has no place {name}")))
}

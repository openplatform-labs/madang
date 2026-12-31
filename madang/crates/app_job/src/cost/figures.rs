//! What one of the lowest elements costs, from the documents.

use super::COSTS;
use crate::axis::OF;
use crate::time;
use app_account::entry::LINE;
use app_purchase::line as purchase;
use app_stock::{moves, value};
use mbase::{Date, Dec, Res};
use mkernel::{Domain, Tx, field};
use std::collections::BTreeMap;

/// All of it without tax and in the currency of the company.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Figures {
    /// Ordered, but neither here nor billed: `app_purchase::line::promised`.
    pub promised: Dec,
    /// Bought for the element and still in the warehouse, at the price for which it came.
    pub kept: Dec,
    /// The posted lines of the ledger on accounts for costs.
    pub spent: Dec,
    /// The hours at their standard rates: `time`. Not in the ledger.
    pub labour: Dec,
}

impl Figures {
    pub fn all(&self) -> Res<Dec> {
        Dec::sum(&[self.promised, self.kept, self.spent, self.labour])
    }

    pub(crate) fn add(&self, other: &Figures) -> Res<Figures> {
        Ok(Figures {
            promised: self.promised.add(other.promised)?,
            kept: self.kept.add(other.kept)?,
            spent: self.spent.add(other.spent)?,
            labour: self.labour.add(other.labour)?,
        })
    }
}

/// The lines of the ledger that are costs, of a project or not.
pub fn is_cost() -> Domain {
    field("state")
        .eq("posted")
        .and(field("account_type").is_in(COSTS))
}

/// What one of the lowest elements costs. Runs without the rights of the user, so whoever shows it has to ask
/// for these first: `tx.may_record` of its row in `job.cost`.
pub fn figures(tx: &mut Tx, element: i64) -> Res<Figures> {
    figures_on(tx, element, None)
}

/// The same at the end of a day, as the dates of the documents say it.
pub fn figures_on(tx: &mut Tx, element: i64, day: Option<Date>) -> Res<Figures> {
    tx.sudo(|tx| {
        let mut promised = Dec::ZERO;
        for line in tx.search(purchase::MODEL, field(OF).eq(element))? {
            promised = promised.add(purchase::promised_on(tx, line, day)?)?;
        }
        let lines = is_cost().and(field(OF).eq(element));
        let lines = tx.search(LINE, until(lines, day))?;
        Ok(Figures {
            promised,
            kept: kept(tx, element, day)?,
            spent: tx.sum(LINE, &lines, "balance")?,
            labour: time::labour(tx, element, day)?,
        })
    })
}

/// Without what is dated later.
fn until(own: Domain, day: Option<Date>) -> Domain {
    match day {
        Some(day) => own.and(field("date").le(day)),
        None => own,
    }
}

/// What came, and what of it is gone.
#[derive(Default)]
struct Stock {
    came: Dec,
    worth: Dec,
    gone: Dec,
}

fn kept(tx: &mut Tx, element: i64, day: Option<Date>) -> Res<Dec> {
    let mut stock: BTreeMap<i64, Stock> = BTreeMap::new();
    for own in tx.search(moves::MODEL, field(OF).eq(element))? {
        for id in tx.search(value::MODEL, until(field("move_id").eq(own), day))? {
            let Some(product) = tx.link(value::MODEL, id, "product_id")? else {
                continue;
            };
            let quantity = tx.dec(value::MODEL, id, "quantity")?;
            let own = stock.entry(product).or_default();
            if tx.text(value::MODEL, id, "kind")? == "supplier" {
                own.came = own.came.add(quantity)?;
                own.worth = own.worth.add(tx.dec(value::MODEL, id, "amount")?)?;
            } else {
                own.gone = own.gone.sub(quantity)?;
            }
        }
    }
    let mut kept = Dec::ZERO;
    for own in stock.values() {
        // More may have gone than came for it: the rest was in the warehouse before.
        let left = own.came.sub(own.gone.max(Dec::ZERO))?;
        if left.is_positive() && own.came.is_positive() {
            kept = kept.add(own.worth.mul_div(left, own.came)?)?;
        }
    }
    Ok(kept)
}

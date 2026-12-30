//! Databases with and without buying, and what always holds in them.

use crate::shared::{ITEM, LINE};
use app_account::category::{Purpose, account_for};
use app_stock::{check, value};
use mbase::{Clock, DateTime, Dec, Error, Res};
use mkernel::*;
use mui::Module;

/// 2026-12-24 09:00 in Korea.
const NOW: i64 = 1_798_070_400;

pub const BELOW: [Module; 3] = [app_base::MODULE, app_stock::MODULE, app_account::MODULE];

pub fn open(modules: &[Module]) -> Res<Db> {
    let mut builder = Builder::new();
    for known in modules {
        (known.models)(&mut builder)?;
    }
    Db::for_tests(builder.build()?, Clock::fixed(DateTime::from_secs(NOW)?))
}

/// Without orders.
pub fn plain() -> Res<Db> {
    let mut modules = BELOW.to_vec();
    modules.push(app_valuation::MODULE);
    open(&modules)
}

/// With orders, which know nothing of this module.
pub fn full() -> Res<Db> {
    let mut modules = BELOW.to_vec();
    modules.push(app_purchase::MODULE);
    modules.push(app_valuation::MODULE);
    open(&modules)
}

fn broken<T>(words: String) -> Res<T> {
    Err(Error::Bug(words))
}

/// The posted balance of the account with this code.
pub fn balance(tx: &mut Tx, code: &str) -> Res<Dec> {
    let own = field("account_id.code")
        .eq(code)
        .and(field("state").eq("posted"));
    let own = tx.search(ITEM, own)?;
    tx.sum(ITEM, &own, "balance")
}

/// The stock accounts have what the stock is worth, for every product.
pub fn agrees(tx: &mut Tx) -> Res<()> {
    check::invariants(tx)?;
    let mut worth = Dec::ZERO;
    for group in tx.group(
        value::MODEL,
        Domain::All,
        &["company_id", "product_id"],
        &["total"],
    )? {
        let keys: Vec<i64> = group
            .keys
            .iter()
            .filter_map(|key| key.as_ref_id())
            .collect();
        let total = group.sums.first().copied().unwrap_or(Dec::ZERO);
        let now = account_for(tx, keys[1], Purpose::Stock)?;
        let mut booked = Dec::ZERO;
        for (account, amount) in app_valuation::balances(tx, keys[1], keys[0])? {
            if account != now {
                return broken(format!(
                    "{amount} of product {} is on another account",
                    keys[1]
                ));
            }
            booked = booked.add(amount)?;
        }
        if booked != total {
            return broken(format!(
                "product {} is worth {total}, booked {booked}",
                keys[1]
            ));
        }
        worth = worth.add(total)?;
    }
    let inventory = field("account_id.type")
        .eq("inventory")
        .and(field("state").eq("posted"));
    let inventory = tx.search(ITEM, inventory)?;
    let inventory = tx.sum(ITEM, &inventory, "balance")?;
    if inventory != worth {
        return broken(format!(
            "the stock is worth {worth}, the accounts say {inventory}"
        ));
    }
    let posted = field("state").eq("posted");
    for group in tx.group(ITEM, posted, &["move_id"], &["balance"])? {
        if group.sums.first().is_some_and(|sum| !sum.is_zero()) {
            return broken(format!("entry {:?} doesn't balance", group.keys));
        }
    }
    Ok(())
}

/// The clearing account has nothing but what is still open: what came and isn't billed yet, or the other way round.
pub fn clears(tx: &mut Tx) -> Res<()> {
    crate::agreement::holds(tx)?;
    agrees(tx)?;
    let mut open = Dec::ZERO;
    for line in tx.search(LINE, field("kind").eq("item"))? {
        open = open.add(crate::agreement::clearing(tx, line)?)?;
    }
    let account = balance(tx, "2090")?.add(balance(tx, "2099")?)?;
    if account != open {
        return broken(format!("{account} on the clearing account, {open} is open"));
    }
    Ok(())
}

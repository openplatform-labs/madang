//! The invented company with all modules, and the people who work there.

use app_base::demo;
use mbase::{Clock, DateTime, Dec, Error, Res};
use mkernel::*;
use mprogram::standard;
use mui::{Views, declare};
use std::path::Path;

/// 2026-12-24 09:00 in Korea.
const NOW: i64 = 1_798_070_400;
const DAY: i64 = 24 * 60 * 60;

pub const ORDER: &str = "sale.order";
pub const SOLD: &str = "sale.order.line";
pub const PURCHASE: &str = "purchase.order";
pub const BOUGHT: &str = "purchase.order.line";
pub const TRANSFER: &str = "stock.transfer";
pub const GOODS: &str = "stock.move";
pub const QUANT: &str = "stock.quant";
pub const ENTRY: &str = "account.move";
pub const LINE: &str = "account.move.line";
pub const PAYMENT: &str = "account.payment";
pub const MATCH: &str = "account.match";

pub struct Firm {
    pub db: Db,
    pub views: Views,
    now: i64,
}

/// Whatever a story did, PostgreSQL has the same as the memory.
impl Drop for Firm {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.db.compare().unwrap();
        }
    }
}

impl Firm {
    pub fn open() -> Res<Firm> {
        let (registry, views) = declare(standard::MODULES)?;
        let mut db = Db::for_tests(registry, Clock::fixed(DateTime::from_secs(NOW)?))?;
        db.run(&Ctx::system(), standard::load_demo)?;
        Ok(Firm {
            db,
            views: views.office,
            now: NOW,
        })
    }

    /// With its files in this folder. If they are there already, this is a restart, at the same time of day.
    pub fn open_in(folder: &Path, now: Option<i64>) -> Res<Firm> {
        let (registry, views) = declare(standard::MODULES)?;
        let clock = Clock::fixed(DateTime::from_secs(now.unwrap_or(NOW))?);
        let mut db = Db::open(folder, registry, clock)?;
        if now.is_none() {
            db.run(&Ctx::system(), standard::load_demo)?;
        }
        let now = now.unwrap_or(NOW);
        Ok(Firm {
            db,
            views: views.office,
            now,
        })
    }

    pub fn now(&self) -> i64 {
        self.now
    }

    pub fn pass_days(&mut self, days: i64) -> Res<()> {
        self.now = self.now.saturating_add(days.saturating_mul(DAY));
        self.db.clock().set(DateTime::from_secs(self.now)?);
        Ok(())
    }

    /// Without rights, to prepare and to look.
    pub fn look<T, F: FnOnce(&mut Tx) -> Res<T>>(&mut self, work: F) -> Res<T> {
        self.db.run(&Ctx::system(), work)
    }

    /// As one of the people of the demo.
    pub fn work<T, F: FnOnce(&mut Tx) -> Res<T>>(&mut self, login: &str, work: F) -> Res<T> {
        let user = self.look(|tx| demo::user(tx, login))?;
        self.db.run(&Ctx::user(user), work)
    }
}

pub fn dec(text: &str) -> Dec {
    Dec::parse(text).unwrap()
}

/// The posted balance of the account with this code.
pub fn balance(tx: &mut Tx, code: &str) -> Res<Dec> {
    let own = field("state")
        .eq("posted")
        .and(field("account_id.code").eq(code));
    let lines = tx.search(LINE, own)?;
    tx.sum(LINE, &lines, "balance")
}

pub fn wrong<T>(words: String) -> Res<T> {
    Err(Error::Bug(words))
}

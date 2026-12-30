//! For the tests of this crate and of the modules: a program in memory, and a small browser that talks to it.

mod browser;

pub use browser::Browser;

use crate::app::{App, Channels, Module, Rules, declare};
use mbase::{Clock, DateTime, Res};
use mkernel::{Ctx, Db, Registry, Tx};
use std::path::Path;

/// 2026-12-24 09:00 in Korea.
const NOW: i64 = 1_798_070_400;
/// Enough to test the way. The real number would take seconds in a debug build.
pub const HASH_ROUNDS: u32 = 2;

/// Runs these modules on an empty database in memory, on 2026-12-24, 9 o'clock.
pub fn open(modules: &[Module]) -> Res<App> {
    start(modules, None)
}

/// The same on a data folder, which is made if it isn't there. Drop the program before you open the folder again, with
/// other modules or as the next version would.
pub fn open_in(modules: &[Module], folder: &Path) -> Res<App> {
    start(modules, Some(folder))
}

fn start(modules: &[Module], folder: Option<&Path>) -> Res<App> {
    let (registry, views) = declare(modules)?;
    open_with(registry, views, folder)
}

/// The same with declarations that not only modules have made. Without a folder it stays in memory.
pub fn open_with(registry: Registry, views: Channels, folder: Option<&Path>) -> Res<App> {
    let now = DateTime::from_secs(NOW)?;
    let db = match folder {
        Some(folder) => Db::open(folder, registry, Clock::fixed(now))?,
        None => Db::for_tests(registry, Clock::fixed(now))?,
    };
    let rules = Rules {
        hash_rounds: HASH_ROUNDS,
        ..Rules::default()
    };
    Ok(App::new(db, views, Clock::fixed(now), rules))
}

/// Makes a user with these groups. The password is the login, twice.
pub fn user(app: &App, login: &str, groups: &[&str]) -> Res<i64> {
    let password = crate::password::hash(&login.repeat(2), HASH_ROUNDS)?;
    app.run(&Ctx::system(), |tx: &mut Tx| {
        let mut ids = Vec::new();
        for group in groups {
            ids.extend(tx.search("res.groups", mkernel::field("code").eq(*group))?);
        }
        let vals = mkernel::vals! {
            "name" => login,
            "login" => login,
            "password" => password.as_str(),
            "group_ids" => ids,
        };
        tx.create("res.users", vals)
    })
}

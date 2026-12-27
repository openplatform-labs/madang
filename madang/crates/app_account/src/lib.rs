//! Bookkeeping: accounts, journals, taxes and payment terms, entries and invoices, payments and how they are matched,
//! and the reports. `API.md` lists the models, the functions and the places where later modules hook in.

pub mod account;
pub mod category;
mod currency;
pub mod demo;
pub mod entry;
mod home;
pub mod invoice;
pub mod journal;
pub mod matching;
mod partner;
pub mod payment;
mod product;
mod report;
mod seed;
pub mod settings;
pub mod tax;
pub mod term;

use app_base::PARTNER_MANAGER;
use mbase::{Error, Res};
use mkernel::{Builder, Input, Tx};
use mui::{Module, Screens};

pub const MODULE: Module = Module {
    models: register,
    screens,
    admin: mui::no_screens,
};

/// Reads the books.
pub const READER: &str = "account.reader";
/// Writes and posts entries, invoices and payments.
pub const USER: &str = "account.user";
/// Sets up accounts, journals, taxes and payment terms, and closes periods.
pub const MANAGER: &str = "account.manager";

pub fn register(b: &mut Builder) -> Res<()> {
    b.group(READER, "장부 조회", &[app_base::COST]);
    b.group(USER, "회계", &[READER, PARTNER_MANAGER]);
    b.group(MANAGER, "회계 관리", &[USER]);
    account::register(b)?;
    journal::register(b)?;
    tax::register(b)?;
    term::register(b)?;
    settings::register(b)?;
    category::register(b)?;
    product::register(b)?;
    partner::register(b)?;
    entry::register(b)?;
    // The entries of the stock say what the goods have cost.
    b.secret_model(entry::MODEL);
    b.secret_model(entry::LINE);
    currency::register(b)?;
    matching::register(b)?;
    payment::register(b)?;
    b.seed(seed::seed);
    Ok(())
}

/// The order here is the order in the rail.
pub fn screens(s: &mut Screens) {
    s.stage_group("account", REPORTS, "보고서");
    s.stage_group("base", SETUP, "회계 설정");
    entry::screens(s);
    payment::screens(s);
    matching::screens(s);
    report::screens(s);
    account::screens(s);
    journal::screens(s);
    tax::screens(s);
    term::screens(s);
    settings::screens(s);
    category::screens(s);
    product::screens(s);
    partner::screens(s);
    home::screens(s);
}

/// Where lists and reports stand in the rail.
pub(crate) const STAGE: &str = "account";
pub(crate) const REPORTS: &str = "account.reports";
pub(crate) const SETUP: &str = "account.setup";

/// A mistake of the user, in words for the screen.
pub(crate) fn refuse(text: &str) -> Error {
    Error::Invalid(text.to_string())
}

/// For dates in dialogs and reports that begin with today.
pub(crate) fn this_day(tx: &mut Tx) -> Res<Input> {
    Ok(tx.today().into())
}

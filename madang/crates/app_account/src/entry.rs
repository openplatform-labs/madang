//! Entries of the general ledger: `account.move` and its lines `account.move.line`. Invoices, bills and refunds are
//! entries too. Theirs have items, which say what was sold or bought, and posting adds the lines for taxes and for what
//! is due. Every line of the ledger is a line of an entry, so all reports are sums of these lines.

pub(crate) mod amounts;
mod document;
pub(crate) mod held;
mod kind;
mod line;
mod post;
mod refund;
mod reset;
mod residual;
mod reverse;
mod screens;
mod seal;
mod size;
mod write_up;

pub use held::release;
pub use kind::Kind;
pub(crate) use line::sides;
pub(crate) use refund::{refundable, sources};
pub(crate) use reset::{give_up, unpost};
pub(crate) use reverse::{check_payment_kept, mirror};
pub(crate) use screens::screens;

use crate::refuse;
use mbase::Res;
use mkernel::*;

pub const MODEL: &str = "account.move";
pub const LINE: &str = "account.move.line";

pub(crate) const STATES: [(&str, &str); 3] = [
    ("draft", "초안"),
    ("posted", "전기됨"),
    ("cancelled", "취소"),
];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    document::register(b)?;
    line::register(b)
}

/// Makes a draft of a general entry. `vals` are fields of `account.move`: usually `date`, `ref` and `origin`, and
/// `journal_id` if it isn't the general one of the settings. Each of `lines` has `account_id`, `debit` or `credit`, and
/// if wanted `name`, `partner_id` (which receivable and payable accounts need) and fields of other modules. Amounts are in
/// the currency of the company; a line in another one also has `currency_id` and `amount_currency`, below zero for a
/// credit. Runs without the rights of the user.
pub fn create(tx: &mut Tx, vals: Vals, lines: Vec<Vals>) -> Res<i64> {
    let mut vals = vals.set("kind", Kind::Entry.code());
    vals.put(
        "line_ids",
        lines.into_iter().map(Cmd::Create).collect::<Vec<Cmd>>(),
    );
    tx.sudo(|tx| tx.create(MODEL, vals))
}

/// The same, and posts it. `vals` need a `date`, or it is today.
pub fn create_posted(tx: &mut Tx, vals: Vals, lines: Vec<Vals>) -> Res<i64> {
    let entry = create(tx, vals, lines)?;
    post(tx, &[entry])?;
    Ok(entry)
}

/// Posts drafts of any kind, with everything that other modules do before and after it. Runs without the rights of the
/// user.
pub fn post(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    tx.sudo(|tx| tx.run_action(MODEL, "post", ids, &Vals::new()))?;
    Ok(())
}

pub(crate) fn company_of(tx: &mut Tx, id: i64) -> Res<i64> {
    let company = tx.link(MODEL, id, "company_id")?;
    company.ok_or_else(|| refuse("'회사'를 정해 주십시오."))
}

//! The difference that is left in the books when an amount in another currency was settled at another rate.

use super::MODEL;
use crate::entry::{self, LINE, sides};
use crate::settings;
use mbase::{Date, Dec, Error, Res};
use mkernel::*;

pub(super) struct Settled {
    pub id: i64,
    /// The one on the account of what was matched.
    pub line: i64,
}

/// Posts an entry that takes `rest` off the line. What is left of a debit is a loss, and of a credit a gain. It
/// `takes_back` if one of the matched entries does.
pub(super) fn settle_rest(
    tx: &mut Tx,
    line: i64,
    rest: Dec,
    is_debit: bool,
    date: Date,
    takes_back: bool,
) -> Res<Settled> {
    let company = tx.link(LINE, line, "company_id")?;
    let company = company.ok_or_else(|| Error::Bug(format!("line #{line} has no company")))?;
    let journal = settings::link(tx, company, "exchange_journal_id")?;
    let result = settings::link(tx, company, if is_debit { "loss_id" } else { "gain_id" })?;
    let signed = if is_debit { rest.neg()? } else { rest };
    let (debit, credit) = sides(signed)?;
    let own = vals! {
        "sequence" => 1,
        "name" => "환율 차이",
        "account_id" => tx.link(LINE, line, "account_id")?,
        "partner_id" => tx.link(LINE, line, "partner_id")?,
        "currency_id" => tx.link(LINE, line, "currency_id")?,
        "debit" => debit,
        "credit" => credit,
        "amount_currency" => Dec::ZERO,
    };
    let other = vals! {
        "sequence" => 2,
        "name" => if is_debit { "환차손" } else { "환차익" },
        "account_id" => result,
        "debit" => credit,
        "credit" => debit,
    };
    let vals = vals! {
        "journal_id" => journal,
        "company_id" => company,
        "partner_id" => tx.link(LINE, line, "partner_id")?,
        "date" => date,
        "is_exchange" => true,
        "takes_back" => takes_back,
        "origin" => tx.text(LINE, line, "number")?,
    };
    let id = entry::create_posted(tx, vals, vec![own, other])?;
    let lines = tx.links(entry::MODEL, id, "line_ids")?;
    let line = lines.first().copied();
    let line = line.ok_or_else(|| Error::Bug("an entry without lines".to_string()))?;
    Ok(Settled { id, line })
}

/// The entry stays, and another one takes it back. The two are matched with each other.
pub(super) fn take_back(tx: &mut Tx, id: i64) -> Res<()> {
    let matched = field("is_exchange").eq(true).and(
        field("debit_move_id")
            .eq(id)
            .or(field("credit_move_id").eq(id)),
    );
    let matched = tx.search(MODEL, matched)?;
    tx.delete(MODEL, &matched)?;
    let company = entry::company_of(tx, id)?;
    let date = tx.date(entry::MODEL, id, "date")?.unwrap_or(tx.today());
    let date = settings::open_day(tx, company, date)?;
    let back = entry::mirror(tx, id, date)?;
    tx.set(entry::MODEL, back, "is_exchange", true)?;
    entry::post(tx, &[back])?;
    Ok(())
}

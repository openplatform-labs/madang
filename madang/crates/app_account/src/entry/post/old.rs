//! What an entry takes back. Refunds and reversals of an old entry may use everything that it had, also if it has been
//! archived since: taking something back must always be possible.

use crate::entry::kind::Kind;
use crate::entry::{LINE, MODEL};
use mbase::{Date, Res};
use mkernel::Tx;
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Old {
    /// Number, day of the document and day in the books.
    pub documents: Vec<(String, Date, Date)>,
    pub taxes: BTreeSet<i64>,
    accounts: BTreeSet<i64>,
    journals: BTreeSet<i64>,
    pub currencies: BTreeSet<i64>,
    /// The accounts of what was owed.
    owed: BTreeSet<i64>,
    /// It was written by the program because something else is taken back, such as goods.
    follows: bool,
}

impl Old {
    /// The posted entries behind this one: that which it reverses, and those whose items its own items refund.
    pub(super) fn of(tx: &mut Tx, id: i64, kind: Kind) -> Res<Old> {
        let mut entries = BTreeSet::new();
        if !kind.is_invoice() {
            entries.extend(tx.link(MODEL, id, "reversed_id")?);
        }
        for item in tx.links(MODEL, id, "item_ids")? {
            entries.extend(tx.link(LINE, item, "refund_of.item_of")?);
        }
        let mut old = Old {
            follows: tx.flag(MODEL, id, "takes_back")?,
            ..Old::default()
        };
        for entry in entries {
            if tx.text(MODEL, entry, "state")? == "posted" {
                old.add(tx, entry)?;
            }
        }
        Ok(old)
    }

    fn add(&mut self, tx: &mut Tx, entry: i64) -> Res<()> {
        if let Some(date) = tx.date(MODEL, entry, "date")? {
            let written = tx.date(MODEL, entry, "invoice_date")?.unwrap_or(date);
            let name = tx.text(MODEL, entry, "name")?;
            self.documents.push((name, written, date));
        }
        self.journals.extend(tx.link(MODEL, entry, "journal_id")?);
        self.currencies
            .extend(tx.link(MODEL, entry, "currency_id")?);
        for line in tx.links(MODEL, entry, "line_ids")? {
            let account = tx.link(LINE, line, "account_id")?;
            self.accounts.extend(account);
            if tx.text(LINE, line, "kind")? == "due" {
                self.owed.extend(account);
            }
            self.taxes.extend(tx.links(LINE, line, "tax_ids")?);
            self.taxes.extend(tx.link(LINE, line, "tax_id")?);
        }
        Ok(())
    }

    pub(super) fn has_account(&self, id: i64) -> bool {
        self.follows || self.accounts.contains(&id)
    }

    pub(super) fn has_journal(&self, id: i64) -> bool {
        self.follows || self.journals.contains(&id)
    }

    /// Where a refund has to stand to settle what it takes back, if that is one account.
    pub(super) fn owed(&self) -> Option<i64> {
        match self.owed.len() {
            1 => self.owed.first().copied(),
            _ => None,
        }
    }
}

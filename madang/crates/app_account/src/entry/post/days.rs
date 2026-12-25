//! Which days a document can have when it is posted.

use super::old::Old;
use crate::entry::MODEL;
use crate::entry::kind::Kind;
use mbase::{Error, Res};
use mkernel::*;

/// Gives a document without a day that of the posting. Own days for the books and for paying stay.
pub(super) fn fill(tx: &mut Tx, id: i64) -> Res<()> {
    let today = tx.today();
    let date = tx.date(MODEL, id, "date")?.unwrap_or(today);
    let written = date.min(today);
    let has_term = tx.link(MODEL, id, "term_id")?.is_some();
    let due = tx.date(MODEL, id, "due")?.filter(|_| !has_term);
    let vals = vals! { "invoice_date" => written, "date" => date };
    tx.write(MODEL, &[id], vals)?;
    if let Some(due) = due
        && due > written
    {
        tx.set(MODEL, id, "due", due)?;
    }
    Ok(())
}

/// Nothing is in the books before it has happened, and nothing is refunded before it was invoiced.
pub(super) fn check(tx: &mut Tx, id: i64, kind: Kind, old: &Old) -> Res<()> {
    let written = tx.date(MODEL, id, "invoice_date")?;
    let booked = tx.date(MODEL, id, "date")?;
    let (Some(written), Some(booked)) = (written, booked) else {
        return Ok(());
    };
    // An old invoice may be ahead of its day. It can be taken back on that day already.
    let (mut last_written, mut last_booked) = (tx.today(), tx.today());
    if kind.is_refund() {
        for (_, first, own) in &old.documents {
            last_written = last_written.max(first.max(own).to_owned());
            last_booked = last_booked.max(*own);
        }
    }
    let days = [
        ("작성일", written, last_written),
        ("전표일", booked, last_booked),
    ];
    for (label, date, last) in days {
        if date > last {
            return Err(Error::Invalid(format!(
                "'{label}'이 {}입니다. {}은(는) 그날이 되어야 전기할 수 있습니다. 그때까지 초안으로 두거나 날짜를 고쳐 주십시오.",
                date.korean(),
                kind.label()
            )));
        }
    }
    if !kind.is_refund() {
        return Ok(());
    }
    for (name, first, own) in &old.documents {
        if written < *first || booked < *own {
            return Err(Error::Invalid(format!(
                "환불은 원래 문서 {name}보다 빠를 수 없습니다. 날짜를 {}이나 그 뒤로 적어 주십시오.",
                (*first).max(*own).korean()
            )));
        }
    }
    Ok(())
}

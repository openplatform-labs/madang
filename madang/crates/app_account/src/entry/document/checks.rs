//! What an entry may not be.

use super::*;

/// A number belongs to its year or month, also after the entry went back to a draft.
pub(super) fn check_series(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let own = tx.text(MODEL, *id, "series")?;
        if own.is_empty() {
            continue;
        }
        let (Some(journal), Some(date)) = (
            tx.link(MODEL, *id, "journal_id")?,
            tx.date(MODEL, *id, "date")?,
        ) else {
            continue;
        };
        let is_refund = Kind::of(tx, *id)?.is_refund();
        if number::series(tx, journal, is_refund, date)? != own {
            let name = tx.text(MODEL, *id, "name")?;
            return Err(Error::Invalid(format!(
                "번호 {name}이(가) 이미 붙어 있습니다. 분개장과 번호의 기간을 바꿀 수 없으니, 취소하고 새로 만들어 주십시오."
            )));
        }
    }
    Ok(())
}

pub(super) fn check_journal(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let kind = Kind::of(tx, *id)?;
        let journal = tx.text(MODEL, *id, "journal_id.type")?;
        let is_trade = matches!(journal.as_str(), "sale" | "purchase");
        let is_fine = if kind.is_document() {
            journal == kind.journal_type()
        } else {
            !is_trade
        };
        if !is_fine {
            return Err(Error::Invalid(format!(
                "'분개장'의 종류가 {}에 맞지 않습니다.",
                kind.label()
            )));
        }
    }
    Ok(())
}

/// A day that follows from the terms is never too early, so this is about one that somebody has typed.
pub(super) fn check_due(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let written = tx.date(MODEL, *id, "invoice_date")?;
        let due = tx.date(MODEL, *id, "due")?;
        if let (Some(written), Some(due)) = (written, due)
            && due < written
            && Kind::of(tx, *id)?.is_document()
        {
            return Err(Error::Invalid(format!(
                "'기한'은 작성일({})보다 빠를 수 없습니다. 기한이나 작성일을 고쳐 주십시오.",
                written.korean()
            )));
        }
    }
    Ok(())
}

/// The same for a document that will have the day of its posting. That is known only when somebody types, not later.
pub(super) fn check_open_due(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let has_day = tx.date(MODEL, *id, "invoice_date")?.is_some();
        let due = tx.date(MODEL, *id, "due")?;
        let is_past = due.is_some_and(|due| due < tx.today());
        if is_past && !has_day && Kind::of(tx, *id)?.is_document() {
            return Err(refuse(
                "'기한'은 작성일보다 빠를 수 없습니다. 작성일을 비워 두면 전기하는 날이 작성일이므로, 기한을 오늘이나 그 뒤로 적어 주십시오.",
            ));
        }
    }
    Ok(())
}

/// Items belong to invoices, and the lines of an invoice are nothing but its items until it is posted.
pub(super) fn check_lines(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let kind = Kind::of(tx, *id)?;
        if !kind.is_document() && !tx.links(MODEL, *id, "item_ids")?.is_empty() {
            return Err(refuse("일반 전표에는 품목이 없습니다."));
        }
        let currency = tx.link(MODEL, *id, "currency_id")?;
        if !kind.is_document() && currency != tx.link(MODEL, *id, "company_id.currency_id")? {
            return Err(refuse(
                "'통화'는 송장에만 정합니다. 일반 전표에서는 줄마다 정해 주십시오.",
            ));
        }
        if kind.is_document() && !is_posted(tx, *id)? {
            let items = tx.links(MODEL, *id, "item_ids")?.len();
            if tx.links(MODEL, *id, "line_ids")?.len() != items {
                return Err(refuse("송장의 분개는 전기할 때 만들어집니다."));
            }
        }
    }
    Ok(())
}

pub(super) fn keep_kind(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if !tx.text(MODEL, *id, "name")?.is_empty() {
            return Err(refuse("번호가 붙은 전표의 '종류'는 바꿀 수 없습니다."));
        }
    }
    Ok(())
}

//! The computed fields of a payment. Most of them are only proposals.

use super::*;

/// Once posted, a payment stays with the partner that it was posted for.
pub(super) fn commercial(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if matches!(
            tx.text(MODEL, *id, "state")?.as_str(),
            "posted" | "reversed"
        ) {
            continue;
        }
        let top = match tx.link(MODEL, *id, "partner_id")? {
            Some(_) => tx.link(MODEL, *id, "partner_id.commercial_id")?,
            None => None,
        };
        tx.assign(MODEL, *id, "commercial_id", top)?;
    }
    Ok(())
}

pub(super) fn usual_role(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let role = match tx.text(MODEL, *id, "direction")?.as_str() {
            "out" => "vendor",
            _ => "customer",
        };
        tx.assign(MODEL, *id, "role", role)?;
    }
    Ok(())
}

pub(super) fn usual_journal(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let Some(company) = tx.link(MODEL, *id, "company_id")? else {
            continue;
        };
        let mut found = journal::first(tx, company, "bank")?;
        if found.is_none() {
            found = journal::first(tx, company, "cash")?;
        }
        tx.assign(MODEL, *id, "journal_id", found)?;
    }
    Ok(())
}

pub(super) fn usual_currency(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut found = None;
        if tx.link(MODEL, *id, "journal_id")?.is_some() {
            found = tx.link(MODEL, *id, "journal_id.currency_id")?;
        }
        if found.is_none() && tx.link(MODEL, *id, "company_id")?.is_some() {
            found = tx.link(MODEL, *id, "company_id.currency_id")?;
        }
        tx.assign(MODEL, *id, "currency_id", found)?;
    }
    Ok(())
}

pub(super) fn is_foreign(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let own = tx.link(MODEL, *id, "book_currency_id")?;
        let is_foreign = tx.link(MODEL, *id, "currency_id")? != own;
        tx.assign(MODEL, *id, "is_foreign", is_foreign)?;
    }
    Ok(())
}

pub(super) fn book_amount(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let (Some(company), Some(from)) = (
            tx.link(MODEL, *id, "company_id")?,
            tx.link(MODEL, *id, "currency_id")?,
        ) else {
            continue;
        };
        let amount = tx.dec(MODEL, *id, "amount")?;
        let date = tx.date(MODEL, *id, "date")?.unwrap_or(tx.today());
        let booked = tx.in_company(Some(company), |tx| {
            let own = currency::of_company(tx)?;
            currency::convert(tx, amount, from, own, date)
        })?;
        tx.assign(MODEL, *id, "book_amount", booked)?;
    }
    Ok(())
}

pub(super) fn usual_write_off(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if let Some(company) = tx.link(MODEL, *id, "company_id")? {
            let settings = settings::of(tx, company)?;
            let account = tx.link(settings::MODEL, settings, "fee_id")?;
            tx.assign(MODEL, *id, "write_off_account_id", account)?;
        }
    }
    Ok(())
}

pub(super) fn unmatched(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut open = Dec::ZERO;
        if tx.link(MODEL, *id, "move_id")?.is_some() {
            for line in tx.links(MODEL, *id, "move_id.line_ids")? {
                if tx.text(LINE, line, "kind")? == "due" {
                    open = open.add(tx.dec(LINE, line, "residual_currency")?)?;
                }
            }
        }
        tx.assign(MODEL, *id, "unmatched", open.abs()?)?;
    }
    Ok(())
}

pub(super) fn label(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut label = tx.text(MODEL, *id, "name")?;
        if label.is_empty() {
            let whose = match tx.link(MODEL, *id, "partner_id")? {
                Some(_) => tx.text(MODEL, *id, "partner_id.label")?,
                None if tx.text(MODEL, *id, "direction")? == "out" => "지급".to_string(),
                None => "수금".to_string(),
            };
            label = format!("{whose} 초안");
        }
        tx.assign(MODEL, *id, "label", label)?;
    }
    Ok(())
}

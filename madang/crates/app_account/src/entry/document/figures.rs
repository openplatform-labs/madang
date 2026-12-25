//! The computed fields of an entry. Most of them are only proposals, until it is posted.

use super::*;

pub(super) fn label(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut label = tx.text(MODEL, *id, "name")?;
        if label.is_empty() {
            let whose = match tx.link(MODEL, *id, "partner_id")? {
                Some(_) => tx.text(MODEL, *id, "partner_id.label")?,
                None => Kind::of(tx, *id)?.label().to_string(),
            };
            label = format!("{whose} 초안");
        }
        tx.assign(MODEL, *id, "label", label.trim())?;
    }
    Ok(())
}

pub(super) fn side(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let kind = Kind::of(tx, *id)?;
        let side = match kind {
            Kind::Entry => Value::Null,
            _ => Value::from(if kind.is_sale() { "sale" } else { "purchase" }),
        };
        tx.assign(MODEL, *id, "side", side)?;
    }
    Ok(())
}

pub(super) fn payment_of(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let payment = tx.links(MODEL, *id, "payment_ids")?.first().copied();
        tx.assign(MODEL, *id, "payment_id", payment)?;
    }
    Ok(())
}

pub(super) fn usual_date(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if is_posted(tx, *id)? {
            continue;
        }
        match tx.date(MODEL, *id, "invoice_date")? {
            Some(date) => tx.assign(MODEL, *id, "date", date)?,
            None => {
                let today = tx.today();
                tx.assign(MODEL, *id, "date", today)?;
            }
        }
    }
    Ok(())
}

/// Whether any amount is in another currency than that of the books.
pub(super) fn is_foreign(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let own = tx.link(MODEL, *id, "company_id.currency_id")?;
        let mut is_foreign = tx.link(MODEL, *id, "currency_id")? != own;
        for line in tx.links(MODEL, *id, "line_ids")? {
            let currency = tx.link(LINE, line, "currency_id")?;
            is_foreign = is_foreign || (currency.is_some() && currency != own);
        }
        tx.assign(MODEL, *id, "is_foreign", is_foreign)?;
    }
    Ok(())
}

/// Whether an entry by hand has to say its currency: not in a company that uses only one.
pub(super) fn has_currencies(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let several = tx.sudo(|tx| tx.count(currency::MODEL, Domain::All))? > 1;
    for id in ids {
        let has = several || tx.flag(MODEL, *id, "is_foreign")?;
        tx.assign(MODEL, *id, "has_currencies", has)?;
    }
    Ok(())
}

/// Once posted, an entry stays with the partner that it was posted for.
pub(super) fn commercial(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if is_posted(tx, *id)? {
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

pub(super) fn usual_journal(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let Some(company) = tx.link(MODEL, *id, "company_id")? else {
            continue;
        };
        let kind = Kind::of(tx, *id)?;
        let mut found = None;
        if kind == Kind::Entry {
            let settings = tx.find(settings::MODEL, field("company_id").eq(company))?;
            if let Some(settings) = settings {
                found = tx.link(settings::MODEL, settings, "general_journal_id")?;
            }
        }
        if found.is_none() {
            found = journal::first(tx, company, kind.journal_type())?;
        }
        tx.assign(MODEL, *id, "journal_id", found)?;
    }
    Ok(())
}

pub(super) fn usual_currency(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut found = None;
        // Lines of a general entry have their own.
        if Kind::of(tx, *id)?.is_document() && tx.link(MODEL, *id, "journal_id")?.is_some() {
            found = tx.link(MODEL, *id, "journal_id.currency_id")?;
        }
        if found.is_none() && tx.link(MODEL, *id, "company_id")?.is_some() {
            found = tx.link(MODEL, *id, "company_id.currency_id")?;
        }
        tx.assign(MODEL, *id, "currency_id", found)?;
    }
    Ok(())
}

pub(super) fn usual_term(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let kind = Kind::of(tx, *id)?;
        let has_partner = tx.link(MODEL, *id, "partner_id")?.is_some();
        let term = match kind {
            Kind::SaleInvoice if has_partner => {
                tx.link(MODEL, *id, "partner_id.commercial_id.payment_term_id")?
            }
            Kind::PurchaseBill if has_partner => {
                tx.link(MODEL, *id, "partner_id.commercial_id.vendor_term_id")?
            }
            _ => None,
        };
        tx.assign(MODEL, *id, "term_id", term)?;
    }
    Ok(())
}

pub(super) fn usual_due(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if is_posted(tx, *id)? {
            continue;
        }
        let from = tx.date(MODEL, *id, "invoice_date")?;
        let from = from.unwrap_or(tx.today());
        let due = match tx.link(MODEL, *id, "term_id")? {
            Some(term) => Some(term::last_due(tx, term, from)?),
            None if Kind::of(tx, *id)?.is_document() => Some(from),
            None => None,
        };
        tx.assign(MODEL, *id, "due", due)?;
    }
    Ok(())
}

/// Most often the same bill came in twice.
pub(super) fn has_same_ref(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let own = tx.text(MODEL, *id, "ref")?;
        let partner = tx.link(MODEL, *id, "commercial_id")?;
        let kind = Kind::of(tx, *id)?;
        let mut is_same = false;
        if !own.is_empty() && partner.is_some() && kind.is_document() {
            let others = field("ref")
                .eq(own)
                .and(field("commercial_id").eq(partner))
                .and(field("kind").eq(kind.code()))
                .and(field("state").ne("cancelled"))
                .and(field("id").ne(*id));
            is_same = tx.sudo(|tx| tx.count(MODEL, others))? > 0;
        }
        tx.assign(MODEL, *id, "has_same_ref", is_same)?;
    }
    Ok(())
}

pub(super) fn totals(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut sums = [Dec::ZERO; 3];
        if Kind::of(tx, *id)?.is_document() {
            let items = tx.links(MODEL, *id, "item_ids")?;
            for (sum, name) in sums.iter_mut().zip(["untaxed", "tax", "total"]) {
                *sum = tx.sum(LINE, &items, name)?;
            }
        } else {
            let lines = tx.links(MODEL, *id, "line_ids")?;
            let debit = tx.sum(LINE, &lines, "debit")?;
            sums = [debit, Dec::ZERO, debit];
        }
        for (sum, name) in sums.iter().zip(["untaxed", "tax", "total"]) {
            tx.assign(MODEL, *id, name, *sum)?;
        }
    }
    Ok(())
}

/// For lists with a sum: what a refund gives back is taken off.
pub(super) fn signed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_refund = Kind::of(tx, *id)?.is_refund();
        for (name, from) in [("signed_total", "total"), ("signed_residual", "residual")] {
            let amount = tx.dec(MODEL, *id, from)?;
            let amount = if is_refund { amount.neg()? } else { amount };
            tx.assign(MODEL, *id, name, amount)?;
        }
    }
    Ok(())
}

pub(super) fn credit_total(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let lines = tx.links(MODEL, *id, "line_ids")?;
        let credit = tx.sum(LINE, &lines, "credit")?;
        tx.assign(MODEL, *id, "credit_total", credit)?;
    }
    Ok(())
}

pub(super) fn book_sums(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let kind = Kind::of(tx, *id)?;
        let lines = tx.links(MODEL, *id, "line_ids")?;
        let debit = tx.sum(LINE, &lines, "debit")?;
        let credit = tx.sum(LINE, &lines, "credit")?;
        let mut net = Dec::ZERO;
        if kind.is_document() {
            for line in &lines {
                if tx.text(LINE, *line, "kind")? == "item" {
                    net = net.add(tx.dec(LINE, *line, "balance")?)?;
                }
            }
            if kind.is_sale() {
                net = net.neg()?;
            }
        }
        tx.assign(MODEL, *id, "book_total", debit)?;
        tx.assign(MODEL, *id, "gap", debit.sub(credit)?)?;
        tx.assign(MODEL, *id, "book_net", net)?;
    }
    Ok(())
}

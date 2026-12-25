//! What an order fills in by itself. People can change most of it.

use super::MODEL;
use app_base::{partner, pricelist};
use app_crm::team as teams;
use mbase::Res;
use mkernel::*;

pub(super) fn kind(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_order = tx.date(MODEL, *id, "confirmed_on")?.is_some();
        let kind = if is_order { "order" } else { "quotation" };
        tx.assign(MODEL, *id, "kind", kind)?;
    }
    Ok(())
}

pub(super) fn commercial(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let top = tx.link(MODEL, *id, "partner_id.commercial_id")?;
        tx.assign(MODEL, *id, "commercial_id", top)?;
    }
    Ok(())
}

pub(super) fn addresses(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let Some(partner) = tx.link(MODEL, *id, "partner_id")? else {
            continue;
        };
        for (name, kind) in [
            ("invoice_partner_id", "invoice"),
            ("delivery_partner_id", "delivery"),
        ] {
            let address = partner::address_for(tx, partner, kind)?;
            tx.assign(MODEL, *id, name, address)?;
        }
    }
    Ok(())
}

pub(super) fn pricelist(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let company = tx.link(MODEL, *id, "company_id")?;
        let list = match tx.link(MODEL, *id, "partner_id")? {
            Some(partner) => tx.in_company(company, |tx| pricelist::for_partner(tx, partner))?,
            None => None,
        };
        tx.assign(MODEL, *id, "pricelist_id", list)?;
    }
    Ok(())
}

pub(super) fn currency(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let own = tx.link(MODEL, *id, "pricelist_id.currency_id")?;
        let own = match own {
            Some(own) => Some(own),
            None => tx.link(MODEL, *id, "company_id.currency_id")?,
        };
        tx.assign(MODEL, *id, "currency_id", own)?;
    }
    Ok(())
}

pub(super) fn term(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let term = tx.link(MODEL, *id, "partner_id.commercial_id.payment_term_id")?;
        tx.assign(MODEL, *id, "term_id", term)?;
    }
    Ok(())
}

pub(super) fn valid_until(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let days = tx.int(MODEL, *id, "company_id.quotation_days")?;
        let days = i32::try_from(days).unwrap_or(0);
        let until = match tx.date(MODEL, *id, "date")? {
            Some(date) if days > 0 => Some(date.add_days(days)?),
            _ => None,
        };
        tx.assign(MODEL, *id, "valid_until", until)?;
    }
    Ok(())
}

/// The team of whoever looks after it. An order that nobody looks after stays with its team.
pub(super) fn team(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let user = tx.link(MODEL, *id, "user_id")?;
        if user.is_none() && !tx.is_new(MODEL, *id)? {
            continue;
        }
        let company = tx.link(MODEL, *id, "company_id")?;
        let team = teams::of(tx, user, company)?;
        tx.assign(MODEL, *id, "team_id", team)?;
    }
    Ok(())
}

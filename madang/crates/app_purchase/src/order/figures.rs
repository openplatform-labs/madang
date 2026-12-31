//! The computed fields of an order.

use super::{MODEL, NOT_CONFIRMED, lines_of};
use crate::{line, partner};
use app_base::{currency, product};
use app_stock::transfer;
use mbase::Res;
use mkernel::*;

pub(super) fn usual_currency(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let partner = tx.link(MODEL, *id, "partner_id")?;
        let Some(company) = tx.link(MODEL, *id, "company_id")? else {
            continue;
        };
        let currency = tx.in_company(Some(company), |tx| match partner {
            Some(partner) => partner::currency_of(tx, partner),
            None => currency::of_company(tx).map(Some),
        })?;
        tx.assign(MODEL, *id, "currency_id", currency)?;
    }
    Ok(())
}

pub(super) fn is_foreign(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let own = tx.link(MODEL, *id, "company_currency_id")?;
        let is_foreign = tx.link(MODEL, *id, "currency_id")? != own;
        tx.assign(MODEL, *id, "is_foreign", is_foreign)?;
    }
    Ok(())
}

pub(super) fn usual_term(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let term = match tx.link(MODEL, *id, "partner_id")? {
            Some(_) => tx.link(MODEL, *id, "partner_id.vendor_term_id")?,
            None => None,
        };
        tx.assign(MODEL, *id, "term_id", term)?;
    }
    Ok(())
}

/// Once the order is given its rate stays, as the goods are valued with it.
pub(super) fn rate(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_fixed = !NOT_CONFIRMED.contains(&tx.text(MODEL, *id, "state")?.as_str());
        if is_fixed && !tx.dec(MODEL, *id, "rate")?.is_zero() {
            continue;
        }
        let company = tx.link(MODEL, *id, "company_id")?;
        let currency = tx.link(MODEL, *id, "currency_id")?;
        let (Some(company), Some(currency)) = (company, currency) else {
            continue;
        };
        let date = match tx.date(MODEL, *id, "ordered_date")? {
            Some(date) => date,
            None => tx.date(MODEL, *id, "date")?.unwrap_or(tx.today()),
        };
        let rate = tx.in_company(Some(company), |tx| currency::rate(tx, currency, date))?;
        tx.assign(MODEL, *id, "rate", rate.value.div(rate.units)?)?;
    }
    Ok(())
}

/// What was agreed, or when the slowest of the goods should be here.
pub(super) fn expected(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if let Some(due) = tx.date(MODEL, *id, "due")? {
            tx.assign(MODEL, *id, "expected", due)?;
            continue;
        }
        let from = match tx.date(MODEL, *id, "ordered_date")? {
            Some(date) => Some(date),
            None => tx.date(MODEL, *id, "date")?,
        };
        let mut days = 0;
        for line in tx.links(MODEL, *id, "line_ids")? {
            days = days.max(tx.int(line::MODEL, line, "delay_days")?);
        }
        let days = i32::try_from(days).unwrap_or(0);
        let expected = from.map(|date| date.add_days(days)).transpose()?;
        tx.assign(MODEL, *id, "expected", expected)?;
    }
    Ok(())
}

/// A day that has passed is only a worry as long as something is still to come.
pub(super) fn awaited(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let state = tx.text(MODEL, *id, "state")?;
        let receipt = tx.text(MODEL, *id, "receipt_state")?;
        let is_awaited = match state.as_str() {
            "cancelled" => false,
            "confirmed" => matches!(receipt.as_str(), "pending" | "partial"),
            _ => true,
        };
        let day = tx.date(MODEL, *id, "expected")?;
        tx.assign(MODEL, *id, "awaited", day.filter(|_| is_awaited))?;
    }
    Ok(())
}

pub(super) fn sums(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let lines = tx.links(MODEL, *id, "line_ids")?;
        for name in ["untaxed", "tax", "total"] {
            let sum = tx.sum(line::MODEL, &lines, name)?;
            tx.assign(MODEL, *id, name, sum)?;
        }
    }
    Ok(())
}

pub(super) fn in_books(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let rate = tx.dec(MODEL, *id, "rate")?;
        for (name, from) in [("book_total", "total"), ("book_untaxed", "untaxed")] {
            let amount = tx.dec(MODEL, *id, from)?.mul(rate)?;
            tx.assign(MODEL, *id, name, amount)?;
        }
    }
    Ok(())
}

pub(super) fn summary(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut products = Vec::new();
        for line in tx.links(MODEL, *id, "line_ids")? {
            products.extend(tx.link(line::MODEL, line, "product_id")?);
        }
        let mut text = match products.first() {
            Some(first) => tx.text(product::MODEL, *first, "full_name")?,
            None => String::new(),
        };
        let others = products.len().saturating_sub(1);
        if others > 0 {
            text = format!("{text} 외 {others}건");
        }
        tx.assign(MODEL, *id, "summary", text)?;
    }
    Ok(())
}

pub(super) fn brief(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut parts = Vec::new();
        if tx.link(MODEL, *id, "partner_id")?.is_some() {
            parts.push(tx.text(MODEL, *id, "partner_id.label")?);
        }
        parts.push(tx.text(MODEL, *id, "summary")?);
        parts.retain(|part| !part.is_empty());
        tx.assign(MODEL, *id, "brief", parts.join(" · "))?;
    }
    Ok(())
}

/// What the receipts say. When the rest isn't wanted any more, what came is all.
pub(super) fn receipt_state(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut is_open = false;
        let mut has_come = false;
        for own in tx.links(MODEL, *id, "transfer_ids")? {
            if tx.link(transfer::MODEL, own, "return_of_id")?.is_some() {
                continue;
            }
            match tx.text(transfer::MODEL, own, "state")?.as_str() {
                "done" => has_come = true,
                "cancelled" => {}
                _ => is_open = true,
            }
        }
        let state = match (has_come, is_open) {
            (false, false) => Value::Null,
            (false, true) => Value::from("pending"),
            (true, true) => Value::from("partial"),
            (true, false) => Value::from("full"),
        };
        tx.assign(MODEL, *id, "receipt_state", state)?;
    }
    Ok(())
}

pub(super) fn to_bill(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let amount = line::still_to_bill(tx, *id)?;
        tx.assign(MODEL, *id, "to_bill", amount)?;
    }
    Ok(())
}

pub(super) fn invoice_state(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut is_owed = false;
        let mut is_billed = false;
        for own in lines_of(tx, *id)? {
            for name in ["owed", "open_amount"] {
                is_owed = is_owed || !tx.dec(line::MODEL, own, name)?.is_zero();
            }
            for name in ["billed", "billed_amount"] {
                is_billed = is_billed || !tx.dec(line::MODEL, own, name)?.is_zero();
            }
        }
        let is_coming = matches!(
            tx.text(MODEL, *id, "receipt_state")?.as_str(),
            "pending" | "partial"
        );
        let state = if is_owed {
            Value::from(if tx.dec(MODEL, *id, "to_bill")?.is_negative() {
                "refund"
            } else {
                "to_bill"
            })
        } else if is_billed && !is_coming {
            Value::from("billed")
        } else {
            Value::Null
        };
        tx.assign(MODEL, *id, "invoice_state", state)?;
    }
    Ok(())
}

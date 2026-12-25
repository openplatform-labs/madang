//! What an item takes from its product and its invoice.

use super::*;

fn is_item(tx: &mut Tx, id: i64) -> Res<bool> {
    Ok(tx.text(LINE, id, "kind")? == "item")
}

/// The invoice of an item, with its kind.
pub(super) fn document(tx: &mut Tx, id: i64) -> Res<Option<Kind>> {
    match tx.link(LINE, id, "item_of")? {
        Some(_) => Ok(Kind::from_code(&tx.text(LINE, id, "item_of.kind")?)),
        None => Ok(None),
    }
}

/// The product and what was written to it, for the books.
pub(super) fn what(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut parts = Vec::new();
        for path in ["product_id.full_name", "name"] {
            let part = tx.text(LINE, *id, path)?;
            if !part.is_empty() {
                parts.push(part);
            }
        }
        tx.assign(LINE, *id, "what", parts.join(" · "))?;
    }
    Ok(())
}

/// What was written to one product says nothing about the next.
pub(super) fn usual_name(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.link(LINE, *id, "product_id")?.is_some() {
            tx.assign(LINE, *id, "name", "")?;
        }
    }
    Ok(())
}

pub(super) fn usual_unit(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let unit = match tx.link(LINE, *id, "product_id")? {
            Some(_) => tx.link(LINE, *id, "product_id.unit_id")?,
            None => None,
        };
        tx.assign(LINE, *id, "unit_id", unit)?;
    }
    Ok(())
}

pub(super) fn usual_taxes(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut taxes = Vec::new();
        if let Some(kind) = document(tx, *id)?
            && is_item(tx, *id)?
            && let Some(company) = tx.link(LINE, *id, "item_of.company_id")?
        {
            let side = if kind.is_sale() { "sale" } else { "purchase" };
            let product = tx.link(LINE, *id, "product_id")?;
            let partner = tx.link(LINE, *id, "item_of.commercial_id")?;
            taxes = tax::usual(tx, side, company, product, partner)?;
        }
        tx.assign(LINE, *id, "tax_ids", taxes)?;
    }
    Ok(())
}

/// Goods that go into stock are not an expense yet: until they are received and billed, they are in transit.
pub(super) fn usual_account(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let Some(kind) = document(tx, *id)? else {
            continue;
        };
        if !is_item(tx, *id)? {
            tx.assign(LINE, *id, "account_id", Value::Null)?;
            continue;
        }
        let mut found = None;
        if let Some(product) = tx.link(LINE, *id, "product_id")? {
            let purpose = if kind.is_sale() {
                Purpose::Revenue
            } else if tx.flag(product::MODEL, product, "is_stocked")? {
                Purpose::Transit
            } else {
                Purpose::Expense
            };
            found = category::find_for(tx, product, purpose)?;
        }
        if found.is_none() && tx.link(LINE, *id, "item_of.journal_id")?.is_some() {
            found = tx.link(LINE, *id, "item_of.journal_id.account_id")?;
        }
        if found.is_none()
            && let Some(company) = tx.link(LINE, *id, "item_of.company_id")?
        {
            let settings = settings::of(tx, company)?;
            let name = if kind.is_sale() {
                "revenue_id"
            } else {
                "expense_id"
            };
            found = tx.link(settings::MODEL, settings, name)?;
        }
        tx.assign(LINE, *id, "account_id", found)?;
    }
    Ok(())
}

pub(super) fn entry_of_item(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if let Some(document) = tx.link(LINE, *id, "item_of")? {
            tx.assign(LINE, *id, "move_id", document)?;
        }
    }
    Ok(())
}

pub(super) fn partner_of_item(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.link(LINE, *id, "item_of")?.is_some() {
            let partner = tx.link(LINE, *id, "item_of.commercial_id")?;
            tx.assign(LINE, *id, "partner_id", partner)?;
        }
    }
    Ok(())
}

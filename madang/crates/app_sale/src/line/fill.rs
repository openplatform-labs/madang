//! What a line takes from its product.

use super::{ITEM, MODEL};
use app_account::tax;
use app_base::product;
use mbase::Res;
use mkernel::*;

/// The text for quotations. The product and its options stand beside it already, so they aren't said again.
pub(super) fn name(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let Some(product) = tx.link(MODEL, *id, "product_id")? else {
            continue;
        };
        let mut parts = Vec::new();
        let text = tx.text(product::MODEL, product, "sale_text")?;
        for part in text.lines() {
            let part = part.trim();
            if !part.is_empty() {
                parts.push(part.to_string());
            }
        }
        let mut names = Vec::new();
        for name in ["name", "full_name", "label"] {
            names.push(tx.text(product::MODEL, product, name)?);
        }
        parts.retain(|part| !names.contains(part));
        tx.assign(MODEL, *id, "name", parts.join(" · "))?;
    }
    Ok(())
}

/// The options and the text in one, for papers that have no place for the options.
pub(crate) fn wording(tx: &mut Tx, id: i64) -> Res<String> {
    let mut parts = Vec::new();
    for option in tx.links(MODEL, id, "option_ids")? {
        parts.push(tx.text(product::OPTION, option, "name")?);
    }
    let text = tx.text(MODEL, id, "name")?;
    if !text.is_empty() {
        parts.push(text);
    }
    Ok(parts.join(" · "))
}

pub(super) fn unit(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let unit = tx.link(MODEL, *id, "product_id.unit_id")?;
        tx.assign(MODEL, *id, "unit_id", unit)?;
    }
    Ok(())
}

pub(super) fn is_goods(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_goods = tx.text(MODEL, *id, "product_id.type")? == "goods";
        tx.assign(MODEL, *id, "is_goods", is_goods)?;
    }
    Ok(())
}

pub(super) fn invoice_rule(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let rule = tx.get(MODEL, *id, "product_id.invoice_rule")?;
        tx.assign(MODEL, *id, "invoice_rule", rule)?;
    }
    Ok(())
}

pub(super) fn taxes(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let company = tx.link(MODEL, *id, "order_id.company_id")?;
        let partner = tx.link(MODEL, *id, "order_id.partner_id")?;
        let product = tx.link(MODEL, *id, "product_id")?;
        let is_item = tx.text(MODEL, *id, "kind")? == ITEM;
        let taxes = match company {
            Some(company) if is_item => tax::usual(tx, "sale", company, product, partner)?,
            _ => Vec::new(),
        };
        tx.assign(MODEL, *id, "tax_ids", taxes)?;
    }
    Ok(())
}

pub(super) fn label(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let order = tx.text(MODEL, *id, "order_id.name")?;
        let mut what = tx.text(MODEL, *id, "product_id.full_name")?;
        if what.is_empty() {
            what = tx.text(MODEL, *id, "name")?;
        }
        tx.assign(MODEL, *id, "label", format!("{order} {what}").trim())?;
    }
    Ok(())
}

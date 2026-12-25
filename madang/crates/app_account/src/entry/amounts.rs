//! What the items of an invoice come to. Taxes may be rounded for the document as a whole, so one item can't be
//! computed without the others.

use super::{LINE, MODEL};
use crate::{settings, tax};
use app_base::currency;
use mbase::{Dec, Res};
use mcalc::tax::{Document, Line, Tax, compute};
use mkernel::Tx;
use std::collections::{BTreeMap, BTreeSet};

pub(super) const DEPENDS: &[&str] = &[
    "kind",
    "item_of.state",
    "item_of.currency_id",
    "item_of.company_id.account_settings_ids.tax_rounding",
    "item_of.item_ids.kind",
    "item_of.item_ids.sequence",
    "item_of.item_ids.quantity",
    "item_of.item_ids.unit_price",
    "item_of.item_ids.discount",
    "item_of.item_ids.tax_ids.kind",
    "item_of.item_ids.tax_ids.amount",
    "item_of.item_ids.tax_ids.price_included",
    "item_of.item_ids.tax_ids.affects_next",
    "item_of.item_ids.tax_ids.affected",
    "item_of.item_ids.tax_ids.sequence",
    "item_of.item_ids.tax_ids.member_ids.amount",
    "item_of.item_ids.tax_ids.member_ids.sequence",
];

pub(super) const READS: &[&str] = &[currency::MODEL, settings::MODEL, tax::MODEL];

/// The items that have amounts, and what they come to, in the same order.
pub(crate) fn of_document(tx: &mut Tx, id: i64) -> Res<Option<(Vec<i64>, Document)>> {
    let (Some(company), Some(currency)) = (
        tx.link(MODEL, id, "company_id")?,
        tx.link(MODEL, id, "currency_id")?,
    ) else {
        return Ok(None);
    };
    let mut items = Vec::new();
    let mut lines = Vec::new();
    let mut known: BTreeMap<Vec<i64>, Vec<Tax>> = BTreeMap::new();
    for item in tx.links(MODEL, id, "item_ids")? {
        if tx.text(LINE, item, "kind")? != "item" {
            continue;
        }
        let taxes = tx.links(LINE, item, "tax_ids")?;
        let engine = match known.get(&taxes) {
            Some(engine) => engine.clone(),
            None => {
                let engine = tax::engine(tx, &taxes)?;
                known.insert(taxes, engine.clone());
                engine
            }
        };
        items.push(item);
        lines.push(Line {
            unit_price: tx.dec(LINE, item, "unit_price")?,
            quantity: tx.dec(LINE, item, "quantity")?,
            discount: tx.dec(LINE, item, "discount")?,
            taxes: engine,
        });
    }
    let step = currency::step(tx, currency)?;
    let rounding = settings::rounding(tx, company)?;
    Ok(Some((items, compute(&lines, rounding, step)?)))
}

/// What is posted stays as it is.
pub(super) fn of_items(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let mut documents = BTreeSet::new();
    let mut wanted = BTreeSet::new();
    for id in ids {
        let Some(document) = tx.link(LINE, *id, "item_of")? else {
            assign(tx, *id, [Dec::ZERO; 3])?;
            continue;
        };
        if tx.text(LINE, *id, "item_of.state")? == "posted" {
            continue;
        }
        if tx.text(LINE, *id, "kind")? == "item" {
            documents.insert(document);
            wanted.insert(*id);
        } else {
            assign(tx, *id, [Dec::ZERO; 3])?;
        }
    }
    for document in documents {
        let Some((items, sums)) = of_document(tx, document)? else {
            continue;
        };
        for (item, amounts) in items.iter().zip(&sums.lines) {
            if wanted.contains(item) {
                assign(tx, *item, [amounts.untaxed, amounts.tax, amounts.total])?;
            }
        }
    }
    Ok(())
}

fn assign(tx: &mut Tx, id: i64, amounts: [Dec; 3]) -> Res<()> {
    for (name, amount) in ["untaxed", "tax", "total"].iter().zip(amounts) {
        tx.assign(LINE, id, name, amount)?;
    }
    Ok(())
}

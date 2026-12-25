use super::amounts::{LineAmounts, TaxShare};
use super::line::{RawLine, counts_in};
use crate::exact::Exact;
use crate::share::round_all;
use mbase::{Dec, Res};
use std::collections::BTreeMap;

/// Which amounts of the lines have to add up to their own rounded sum. The other ones follow from the taxes.
pub(super) enum Keep {
    Untaxed,
    Total,
}

/// Rounds the lines to `step`: each tax and the amounts to `keep` come to their own rounded sums.
pub(super) fn settle(raws: &[RawLine], keep: Keep, step: Dec) -> Res<Vec<LineAmounts>> {
    let amounts = tax_amounts(raws, step)?;
    let kept: Vec<Exact> = match keep {
        Keep::Untaxed => raws.iter().map(|raw| raw.untaxed.clone()).collect(),
        Keep::Total => raws.iter().map(total_of).collect(),
    };
    let kept = round_all(&kept, step)?;

    let mut lines = Vec::new();
    for (index, (raw, kept)) in raws.iter().zip(kept.iter()).enumerate() {
        let amount_of = |tax: i64| amounts.get(&(tax, index)).copied().unwrap_or(Dec::ZERO);
        let mut untaxed = *kept;
        if let Keep::Total = keep {
            for (tax, _) in &raw.taxes {
                untaxed = untaxed.sub(amount_of(tax.id))?;
            }
        }
        let mut shares = Vec::new();
        for (place, (tax, _)) in raw.taxes.iter().enumerate() {
            let mut base = untaxed;
            for (earlier, _) in raw.taxes.iter().take(place) {
                if counts_in(earlier, tax) {
                    base = base.add(amount_of(earlier.id))?;
                }
            }
            shares.push(TaxShare {
                tax: tax.id,
                base,
                amount: amount_of(tax.id),
            });
        }
        lines.push(LineAmounts::of(untaxed, shares)?);
    }
    Ok(lines)
}

fn total_of(raw: &RawLine) -> Exact {
    let taxes = raw.taxes.iter();
    taxes.fold(raw.untaxed.clone(), |sum, (_, amount)| sum.add(amount))
}

/// By tax id and line number.
fn tax_amounts(raws: &[RawLine], step: Dec) -> Res<BTreeMap<(i64, usize), Dec>> {
    let mut by_tax: BTreeMap<i64, Vec<(usize, Exact)>> = BTreeMap::new();
    for (index, raw) in raws.iter().enumerate() {
        for (tax, amount) in &raw.taxes {
            let lines = by_tax.entry(tax.id).or_default();
            lines.push((index, amount.clone()));
        }
    }
    let mut amounts = BTreeMap::new();
    for (tax, lines) in &by_tax {
        let values: Vec<Exact> = lines.iter().map(|(_, amount)| amount.clone()).collect();
        let rounded = round_all(&values, step)?;
        for ((index, _), amount) in lines.iter().zip(rounded.iter()) {
            amounts.insert((*tax, *index), *amount);
        }
    }
    Ok(amounts)
}

use mbase::{Dec, Res};
use std::collections::BTreeMap;

/// `total = untaxed + tax`, and `tax` is the sum of `taxes`, which are in the order that they apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineAmounts {
    pub untaxed: Dec,
    pub tax: Dec,
    pub total: Dec,
    pub taxes: Vec<TaxShare>,
}

/// `base` is the untaxed amount with the earlier taxes that this one is also charged on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaxShare {
    pub tax: i64,
    pub base: Dec,
    pub amount: Dec,
}

/// Every amount is the sum of the lines', so what holds for a line holds here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub untaxed: Dec,
    pub tax: Dec,
    pub total: Dec,
    /// One for each tax, by its id.
    pub taxes: Vec<TaxShare>,
    pub lines: Vec<LineAmounts>,
}

impl LineAmounts {
    pub(crate) fn of(untaxed: Dec, taxes: Vec<TaxShare>) -> Res<LineAmounts> {
        let mut tax = Dec::ZERO;
        for share in &taxes {
            tax = tax.add(share.amount)?;
        }
        Ok(LineAmounts {
            untaxed,
            tax,
            total: untaxed.add(tax)?,
            taxes,
        })
    }

    /// The same amounts taken away, for a discount, a deduction or a refund.
    pub fn neg(&self) -> Res<LineAmounts> {
        let mut taxes = Vec::new();
        for share in &self.taxes {
            taxes.push(TaxShare {
                tax: share.tax,
                base: share.base.neg()?,
                amount: share.amount.neg()?,
            });
        }
        LineAmounts::of(self.untaxed.neg()?, taxes)
    }
}

impl Document {
    pub fn of(lines: Vec<LineAmounts>) -> Res<Document> {
        let mut untaxed = Dec::ZERO;
        let mut by_tax: BTreeMap<i64, (Dec, Dec)> = BTreeMap::new();
        for line in &lines {
            untaxed = untaxed.add(line.untaxed)?;
            for share in &line.taxes {
                let sums = by_tax.entry(share.tax).or_default();
                sums.0 = sums.0.add(share.base)?;
                sums.1 = sums.1.add(share.amount)?;
            }
        }
        let shares = by_tax.iter().map(|(tax, (base, amount))| TaxShare {
            tax: *tax,
            base: *base,
            amount: *amount,
        });
        let sums = LineAmounts::of(untaxed, shares.collect())?;
        Ok(Document {
            untaxed,
            tax: sums.tax,
            total: sums.total,
            taxes: sums.taxes,
            lines,
        })
    }
}

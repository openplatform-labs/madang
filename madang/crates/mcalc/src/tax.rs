//! The tax engine that sales, purchases and invoices share.

mod amount;
mod amounts;
mod document;
mod line;
mod settle;
mod split;

pub use amount::{counts_pieces, part_of, price_of};
pub use amounts::{Document, LineAmounts, TaxShare};
pub use document::compute;
pub use split::{Part, split};

use crate::exact::Exact;
use mbase::{Dec, Error, Res};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tax {
    pub id: i64,
    /// Taxes apply in the order of `(sequence, id)`. The taxes of a group take the group's place.
    pub sequence: i64,
    pub amount: TaxAmount,
    /// Whether the unit price already holds this tax.
    pub price_included: bool,
    /// Whether later taxes are also charged on this one.
    pub affects_next: bool,
    /// Whether this one is also charged on earlier taxes that affect the next.
    pub affected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaxAmount {
    /// 10 means 10% of the amount without the tax.
    Percent(Dec),
    /// 10 means 10% of the amount with the tax.
    Division(Dec),
    /// An amount for each unit of quantity.
    Fixed(Dec),
    /// Of the group's own fields only the place counts. A group in a group is refused.
    Group(Vec<Tax>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub unit_price: Dec,
    pub quantity: Dec,
    /// In percent.
    pub discount: Dec,
    pub taxes: Vec<Tax>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rounding {
    /// Each amount of a line is rounded, and the document is the sum of its lines.
    PerLine,
    /// Only the document's amounts are rounded, and the lines are made to add up to them.
    PerDocument,
}

impl Line {
    /// The amount after the discount, with the taxes that the unit price holds.
    pub(crate) fn price(&self) -> Exact {
        let kept = Exact::one().sub(&Exact::percent(self.discount));
        let quantity = Exact::from(self.quantity);
        Exact::from(self.unit_price).mul(&quantity).mul(&kept)
    }
}

/// The single taxes of a line in the order that they apply.
fn in_order(taxes: &[Tax]) -> Res<Vec<&Tax>> {
    let mut single: Vec<&Tax> = Vec::new();
    for tax in sorted(taxes) {
        match &tax.amount {
            TaxAmount::Group(members) => single.extend(sorted(members)),
            _ => single.push(tax),
        }
    }
    let mut ids: Vec<i64> = single.iter().map(|tax| tax.id).collect();
    ids.sort();
    ids.dedup();
    if ids.len() != single.len() {
        return Err(Error::Invalid(
            "한 품목에 같은 세금을 두 번 적용할 수 없습니다.".to_string(),
        ));
    }
    if single
        .iter()
        .any(|tax| matches!(tax.amount, TaxAmount::Group(_)))
    {
        return Err(Error::Invalid(
            "세금 그룹 안에는 다른 그룹을 넣을 수 없습니다.".to_string(),
        ));
    }
    Ok(single)
}

fn sorted(taxes: &[Tax]) -> Vec<&Tax> {
    let mut sorted: Vec<&Tax> = taxes.iter().collect();
    sorted.sort_by_key(|tax| (tax.sequence, tax.id));
    sorted
}

use super::amounts::{Document, LineAmounts};
use super::line::RawLine;
use super::settle::{Keep, settle};
use super::{Line, Tax, in_order};
use crate::exact::Exact;
use mbase::{Dec, Error, Res, Round};
use std::collections::BTreeMap;

/// The part of a document's total that falls on the lines with the same taxes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    /// Without groups, in the order that they apply.
    pub taxes: Vec<Tax>,
    pub amounts: LineAmounts,
}

/// Splits an amount that is a part of a document, such as a discount or a down payment, into one part for each set of
/// taxes. The parts add up to exactly `total`, and each tax to its rounded share.
/// These amounts are final. The taxes computed anew from their untaxed amounts could differ by a unit.
pub fn split(lines: &[Line], document: &Document, total: Dec, step: Dec) -> Res<Vec<Part>> {
    if lines.len() != document.lines.len() {
        return Err(Error::Bug(
            "the lines are not those of the document".to_string(),
        ));
    }
    if document.total.is_zero() {
        return Err(Error::Invalid(
            "합계가 0인 문서의 금액은 나눌 수 없습니다.".to_string(),
        ));
    }
    if total.round_step(step, Round::Down)? != total {
        return Err(Error::Invalid(
            "금액이 통화의 최소 단위에 맞지 않습니다.".to_string(),
        ));
    }
    let ratio = Exact::from(total).div(&Exact::from(document.total))?;

    let mut by_taxes: BTreeMap<Vec<i64>, RawLine> = BTreeMap::new();
    for (line, amounts) in lines.iter().zip(document.lines.iter()) {
        let taxes = in_order(&line.taxes)?;
        let set = by_taxes
            .entry(taxes.iter().map(|tax| tax.id).collect())
            .or_insert_with(|| RawLine {
                untaxed: Exact::zero(),
                taxes: taxes.iter().map(|tax| (*tax, Exact::zero())).collect(),
            });
        set.untaxed = set.untaxed.add(&Exact::from(amounts.untaxed).mul(&ratio));
        for ((_, sum), share) in set.taxes.iter_mut().zip(amounts.taxes.iter()) {
            *sum = sum.add(&Exact::from(share.amount).mul(&ratio));
        }
    }
    let raws: Vec<RawLine> = by_taxes.into_values().collect();
    let amounts = settle(&raws, Keep::Total, step)?;
    let parts = raws.iter().zip(amounts).map(|(raw, amounts)| Part {
        taxes: raw.taxes.iter().map(|(tax, _)| (*tax).clone()).collect(),
        amounts,
    });
    Ok(parts.collect())
}

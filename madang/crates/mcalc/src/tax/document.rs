use super::amounts::Document;
use super::line::{RawLine, evaluate};
use super::settle::{Keep, settle};
use super::{Line, Rounding, in_order};
use mbase::{Dec, Res};

/// Computes a document in a currency whose smallest amount is `step`, such as 0.01 or 1. Its lines keep their order.
pub fn compute(lines: &[Line], rounding: Rounding, step: Dec) -> Res<Document> {
    let line_step = match rounding {
        Rounding::PerLine => Some(step),
        Rounding::PerDocument => None,
    };
    let mut raws = Vec::new();
    for line in lines {
        raws.push(evaluate(line, &in_order(&line.taxes)?, line_step)?);
    }
    Document::of(settle(&raws, what_to_keep(&raws), step)?)
}

/// If all taxes are in the prices, the customer knows the totals of the lines, so those have to come out.
fn what_to_keep(raws: &[RawLine]) -> Keep {
    let mut taxes = raws.iter().flat_map(|raw| raw.taxes.iter());
    if taxes.all(|(tax, amount)| tax.price_included || amount.is_zero()) {
        Keep::Total
    } else {
        Keep::Untaxed
    }
}

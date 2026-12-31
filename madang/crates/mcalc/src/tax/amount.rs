//! Lines that are billed by an amount and not by a quantity, as work that is paid in parts.

use super::{Line, Rounding, Tax, TaxAmount, compute};
use mbase::{Dec, Res};

/// What the line comes to before any tax is added or taken out: price times quantity after the discount, in steps of
/// `step`.
pub fn price_of(line: &Line, step: Dec) -> Res<Dec> {
    let plain = Line {
        taxes: Vec::new(),
        ..line.clone()
    };
    let sums = compute(&[plain], Rounding::PerLine, step)?;
    Ok(sums.lines.first().map_or(Dec::ZERO, |line| line.untaxed))
}

/// The part of the line that has this price. All of it stays as it is written, so that it comes to the same to the last
/// step; any other part is one piece. Below zero, the quantity is.
pub fn part_of(line: &Line, amount: Dec, step: Dec) -> Res<Line> {
    let whole = price_of(line, step)?;
    if amount == whole {
        return Ok(line.clone());
    }
    let one = if amount.is_negative() {
        Dec::ONE.neg()?
    } else {
        Dec::ONE
    };
    Ok(Line {
        unit_price: amount.abs()?,
        quantity: one,
        discount: Dec::ZERO,
        taxes: line.taxes.clone(),
    })
}

/// Whether one of the taxes is an amount for each piece. A part of an amount has no number of pieces.
pub fn counts_pieces(taxes: &[Tax]) -> bool {
    taxes.iter().any(|tax| match &tax.amount {
        TaxAmount::Fixed(_) => true,
        TaxAmount::Group(members) => members
            .iter()
            .any(|own| matches!(own.amount, TaxAmount::Fixed(_))),
        _ => false,
    })
}

//! What has to stay the same, or change in a known way, when a document changes.

mod cases;

use mbase::Dec;
use mcalc::tax::{Document, Line, LineAmounts, Rounding, Tax, TaxAmount, compute};

/// Runs `check` on every random document, with both ways to round.
#[cfg(test)]
fn each(check: fn(&[Line], Rounding, Dec)) {
    let mut cases = cases::read();
    cases.retain(|case| case.str("kind") == Ok("tax"));
    assert!(cases.len() >= 150, "only {} documents", cases.len());
    for case in &cases {
        let (lines, _, step) = cases::document(case);
        check(&lines, Rounding::PerLine, step);
        check(&lines, Rounding::PerDocument, step);
    }
}

#[test]
fn a_refund_is_the_document_with_the_opposite_sign() {
    each(|lines, rounding, step| {
        let document = compute(lines, rounding, step).unwrap();
        let mut returned = lines.to_vec();
        for line in &mut returned {
            line.quantity = line.quantity.neg().unwrap();
        }
        let refund = compute(&returned, rounding, step).unwrap();
        let opposite: Vec<LineAmounts> = document
            .lines
            .iter()
            .map(|line| line.neg().unwrap())
            .collect();
        assert_eq!(refund, Document::of(opposite).unwrap());
    });
}

#[test]
fn the_order_of_the_lines_does_not_change_the_document() {
    each(|lines, rounding, step| {
        let document = compute(lines, rounding, step).unwrap();
        let mut turned = lines.to_vec();
        turned.reverse();
        let same = compute(&turned, rounding, step).unwrap();
        // Bases can differ by a unit, since a spare one goes to the first of equal lines.
        assert_eq!(same.untaxed, document.untaxed);
        assert_eq!(same.tax, document.tax);
        let amounts = |document: &Document| -> Vec<(i64, Dec)> {
            let shares = document.taxes.iter();
            shares.map(|share| (share.tax, share.amount)).collect()
        };
        assert_eq!(amounts(&same), amounts(&document));
    });
}

#[test]
fn ten_times_the_prices_and_the_step_give_ten_times_the_amounts() {
    each(|lines, rounding, step| {
        let ten = Dec::from(10);
        let mut scaled = lines.to_vec();
        for line in &mut scaled {
            line.unit_price = line.unit_price.mul(ten).unwrap();
            scale_fixed(&mut line.taxes);
        }
        let large = compute(&scaled, rounding, step.mul(ten).unwrap()).unwrap();
        let document = compute(lines, rounding, step).unwrap();
        for (large, line) in large.lines.iter().zip(&document.lines) {
            assert_eq!(large.untaxed, line.untaxed.mul(ten).unwrap());
            for (large, share) in large.taxes.iter().zip(&line.taxes) {
                assert_eq!(large.amount, share.amount.mul(ten).unwrap());
            }
        }
        assert_eq!(large.total, document.total.mul(ten).unwrap());
    });
}

#[cfg(test)]
fn scale_fixed(taxes: &mut [Tax]) {
    for tax in taxes {
        match &mut tax.amount {
            TaxAmount::Fixed(each) => *each = each.mul(Dec::from(10)).unwrap(),
            TaxAmount::Group(members) => scale_fixed(members),
            _ => {}
        }
    }
}

#[test]
fn a_line_split_in_two_does_not_change_the_document() {
    each(|lines, _, step| {
        let mut split = Vec::new();
        for line in lines {
            let part = line.quantity.mul(Dec::parse("0.3").unwrap()).unwrap();
            let rest = line.quantity.sub(part).unwrap();
            for quantity in [part, rest] {
                split.push(Line {
                    quantity,
                    ..line.clone()
                });
            }
        }
        let document = compute(lines, Rounding::PerDocument, step).unwrap();
        let same = compute(&split, Rounding::PerDocument, step).unwrap();
        assert_eq!(same.untaxed, document.untaxed);
        assert_eq!(same.tax, document.tax);
    });
}

#[test]
fn a_document_rounded_by_line_is_the_sum_of_its_lines() {
    each(|lines, _, step| {
        let mut alone = Vec::new();
        for line in lines {
            let line = std::slice::from_ref(line);
            alone.extend(compute(line, Rounding::PerLine, step).unwrap().lines);
        }
        let document = compute(lines, Rounding::PerLine, step).unwrap();
        assert_eq!(document, Document::of(alone).unwrap());
    });
}

//! Document discounts and down payments. The first example is that of docs/analysis/crm-sale.md 5.2.

use mbase::{Dec, Error};
use mcalc::money;
use mcalc::tax::{Document, Line, LineAmounts, Rounding, Tax, TaxAmount, compute, split};
use mcalc::tax::{counts_pieces, part_of, price_of};

#[cfg(test)]
fn dec(text: &str) -> Dec {
    Dec::parse(text).unwrap()
}

#[cfg(test)]
fn line(price: &str, quantity: &str, tax: Option<(i64, &str)>) -> Line {
    let tax = tax.map(|(id, rate)| Tax {
        id,
        sequence: 1,
        amount: TaxAmount::Percent(dec(rate)),
        price_included: false,
        affects_next: false,
        affected: true,
    });
    Line {
        unit_price: dec(price),
        quantity: dec(quantity),
        discount: Dec::ZERO,
        taxes: tax.into_iter().collect(),
    }
}

#[cfg(test)]
fn show(amounts: &LineAmounts) -> String {
    format!("{} + {} = {}", amounts.untaxed, amounts.tax, amounts.total)
}

/// The document after the parts are taken away.
#[cfg(test)]
fn without(document: &Document, parts: &[LineAmounts]) -> Document {
    let mut lines = document.lines.clone();
    lines.extend(parts.iter().map(|part| part.neg().unwrap()));
    Document::of(lines).unwrap()
}

#[test]
fn a_down_payment_and_the_rest_make_the_order() {
    let lines = vec![line("12.12", "12.12", Some((1, "23"))); 2];
    let order = compute(&lines, Rounding::PerDocument, dec("0.01")).unwrap();
    let down = money::percent_of(order.total, dec("30"), dec("0.01")).unwrap();
    let parts = split(&lines, &order, down, dec("0.01")).unwrap();
    assert_eq!(parts.len(), 1);
    assert_eq!(show(&parts[0].amounts), "88.14 + 20.27 = 108.41");

    let rest = without(&order, &[parts[0].amounts.clone()]);
    assert_eq!(rest.untaxed, dec("205.65"));
    assert_eq!(rest.tax, dec("47.30"));
    assert_eq!(rest.total, dec("252.95"));
}

#[test]
fn each_set_of_taxes_gets_its_part() {
    let lines = [
        line("70", "1", Some((1, "10"))),
        line("20", "1", None),
        line("30", "1", Some((1, "10"))),
        line("50", "1", Some((2, "20"))),
    ];
    let document = compute(&lines, Rounding::PerDocument, Dec::ONE).unwrap();
    assert_eq!(document.total, dec("190"));
    let parts = split(&lines, &document, dec("19"), Dec::ONE).unwrap();
    let shown: Vec<String> = parts.iter().map(|part| show(&part.amounts)).collect();
    assert_eq!(shown, ["2 + 0 = 2", "10 + 1 = 11", "5 + 1 = 6"]);
    let taxes: Vec<usize> = parts.iter().map(|part| part.taxes.len()).collect();
    assert_eq!(taxes, [0, 1, 1]);
}

#[test]
fn any_amount_is_split_without_a_loss() {
    let lines = [
        line("33.33", "1", Some((1, "10"))),
        line("0.01", "1", None),
        line("66.67", "3", Some((2, "7"))),
        line("-5.55", "1", Some((1, "10"))),
    ];
    let document = compute(&lines, Rounding::PerDocument, dec("0.01")).unwrap();
    for cents in 0..400 {
        let total = Dec::from(cents).mul(dec("0.61")).unwrap();
        let parts = split(&lines, &document, total, dec("0.01")).unwrap();
        let amounts: Vec<LineAmounts> = parts.into_iter().map(|part| part.amounts).collect();
        assert_eq!(Document::of(amounts.clone()).unwrap().total, total);
        let rest = without(&document, &amounts);
        assert_eq!(rest.total, document.total.sub(total).unwrap());
    }
}

#[test]
fn the_whole_document_gives_itself() {
    let lines = [
        line("33.33", "1", Some((1, "10"))),
        line("66.67", "3", Some((2, "7"))),
    ];
    let document = compute(&lines, Rounding::PerLine, dec("0.01")).unwrap();
    let parts = split(&lines, &document, document.total, dec("0.01")).unwrap();
    let amounts: Vec<LineAmounts> = parts.into_iter().map(|part| part.amounts).collect();
    assert_eq!(amounts, document.lines);
}

#[test]
fn bad_input_is_an_error() {
    let lines = [line("10", "1", None)];
    let document = compute(&lines, Rounding::PerLine, dec("0.01")).unwrap();
    let finer = split(&lines, &document, dec("0.001"), dec("0.01"));
    assert!(matches!(finer, Err(Error::Invalid(_))));
    let free = [line("0", "1", None)];
    let nothing = compute(&free, Rounding::PerLine, dec("0.01")).unwrap();
    let result = split(&free, &nothing, Dec::ONE, dec("0.01"));
    assert!(matches!(result, Err(Error::Invalid(_))));
}

#[test]
fn the_whole_of_an_amount_stays_as_it_is_written() {
    let step = dec("1");
    let own = line("333.3333", "3", Some((1, "10")));
    assert_eq!(price_of(&own, step).unwrap(), dec("1000"));
    assert_eq!(part_of(&own, dec("1000"), step).unwrap(), own);
    let part = part_of(&own, dec("-400"), step).unwrap();
    assert_eq!((part.unit_price, part.quantity), (dec("400"), dec("-1")));
    assert_eq!(price_of(&part, step).unwrap(), dec("-400"));
    assert!(!counts_pieces(&own.taxes));
}

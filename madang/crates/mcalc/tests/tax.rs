//! Worked examples of docs/analysis/account.md 4 and crm-sale.md 4.2, and rules that hold for any document.

use mbase::{Dec, Error};
use mcalc::tax::TaxAmount::{Division, Fixed, Group, Percent};
use mcalc::tax::{Document, Line, Rounding, Tax, TaxAmount, compute};

#[cfg(test)]
fn dec(text: &str) -> Dec {
    Dec::parse(text).unwrap()
}

/// On top of the price, charged on earlier taxes, but not a base for later ones.
fn tax(id: i64, amount: TaxAmount) -> Tax {
    Tax {
        id,
        sequence: id,
        amount,
        price_included: false,
        affects_next: false,
        affected: true,
    }
}

fn included(tax: Tax) -> Tax {
    Tax {
        price_included: true,
        ..tax
    }
}

fn compounding(tax: Tax) -> Tax {
    Tax {
        affects_next: true,
        ..tax
    }
}

fn unaffected(tax: Tax) -> Tax {
    Tax {
        affected: false,
        ..tax
    }
}

#[cfg(test)]
fn line(price: &str, quantity: &str, taxes: &[Tax]) -> Line {
    Line {
        unit_price: dec(price),
        quantity: dec(quantity),
        discount: Dec::ZERO,
        taxes: taxes.to_vec(),
    }
}

#[cfg(test)]
fn show(document: &Document) -> String {
    let taxes: Vec<String> = document
        .taxes
        .iter()
        .map(|share| share.amount.to_string())
        .collect();
    format!(
        "{} + {} = {}",
        document.untaxed,
        taxes.join(" + "),
        document.total
    )
}

/// Checks a single line, which has to come out the same with both ways to round.
#[cfg(test)]
fn check(line: Line, expected: &str) {
    for rounding in [Rounding::PerLine, Rounding::PerDocument] {
        let document = compute(std::slice::from_ref(&line), rounding, dec("0.01")).unwrap();
        assert_eq!(show(&document), expected, "{rounding:?}");
    }
}

#[test]
fn taxes_on_top() {
    let ten = compounding(tax(1, Percent(dec("10"))));
    let twenty = tax(2, Percent(dec("20")));
    check(
        line("100", "1", &[ten.clone(), twenty.clone()]),
        "100 + 10 + 22 = 132",
    );
    check(
        line("100", "1", &[ten, unaffected(twenty)]),
        "100 + 10 + 20 = 130",
    );
}

#[test]
fn a_fixed_tax_counts_units() {
    let fixed = compounding(tax(1, Fixed(dec("1.5"))));
    let ten = tax(2, Percent(dec("10")));
    let taxes = [fixed, ten];
    check(line("20", "3", &taxes), "60 + 4.5 + 6.45 = 70.95");
    check(line("20", "-3", &taxes), "-60 + -4.5 + -6.45 = -70.95");
    check(line("-20", "3", &taxes), "-60 + -4.5 + -6.45 = -70.95");
    check(line("0", "2", &taxes), "0 + 3 + 0.3 = 3.3");
}

#[test]
fn taxes_in_the_price() {
    check(
        line("10", "1", &[included(tax(1, Percent(dec("21"))))]),
        "8.26 + 1.74 = 10",
    );
    let fixed = included(tax(1, Fixed(dec("1"))));
    let ten = included(tax(2, Percent(dec("10"))));
    check(line("122", "1", &[fixed, ten]), "110 + 1 + 11 = 122");
    let pair = [
        included(tax(1, Percent(dec("10")))),
        included(tax(2, Percent(dec("5")))),
    ];
    check(line("100", "1", &pair), "86.95 + 8.7 + 4.35 = 100");
    let compound = [
        included(compounding(tax(1, Percent(dec("10"))))),
        included(tax(2, Percent(dec("5")))),
    ];
    check(line("115.5", "1", &compound), "100 + 10 + 5.5 = 115.5");
}

#[test]
fn an_amount_is_its_rate_of_its_base() {
    // The second tax is in the price but also charged on the first, which is not.
    let taxes = [
        compounding(tax(1, Percent(dec("10")))),
        included(tax(2, Percent(dec("20")))),
    ];
    check(line("122", "1", &taxes), "100 + 10 + 22 = 132");
    // Both are charged on the untaxed amount, although only one affects a later tax.
    let taxes = [
        included(tax(1, Percent(dec("10")))),
        included(compounding(tax(2, Percent(dec("15"))))),
    ];
    check(line("125", "1", &taxes), "100 + 10 + 15 = 125");
}

#[test]
fn a_tax_in_the_price_and_one_on_top() {
    let ten = included(tax(1, Percent(dec("10"))));
    let twenty = tax(2, Percent(dec("20")));
    check(
        line("110", "1", &[ten.clone(), twenty.clone()]),
        "100 + 10 + 20 = 130",
    );
    check(
        line("110", "1", &[compounding(ten), twenty]),
        "100 + 10 + 22 = 132",
    );
}

#[test]
fn division_taxes_are_a_part_of_the_gross_amount() {
    let ten = tax(1, Division(dec("10")));
    check(line("90", "1", std::slice::from_ref(&ten)), "90 + 10 = 100");
    check(line("100", "1", &[included(ten.clone())]), "90 + 10 = 100");
    // Side by side they share one gross amount.
    let five = tax(2, Division(dec("5")));
    check(line("85", "1", &[ten.clone(), five]), "85 + 10 + 5 = 100");
    // One on top of the other, each has its own.
    let taxes = [compounding(ten), tax(2, Division(dec("10")))];
    check(line("81", "1", &taxes), "81 + 9 + 10 = 100");
}

#[test]
fn rates_without_an_answer_are_refused() {
    let all_but_nothing = [included(tax(1, Percent(dec("-100"))))];
    let nothing_left = [tax(1, Division(dec("60"))), tax(2, Division(dec("40")))];
    for taxes in [&all_but_nothing[..], &nothing_left[..]] {
        let lines = [line("50", "1", taxes)];
        let result = compute(&lines, Rounding::PerDocument, dec("0.01"));
        assert!(matches!(result, Err(Error::Invalid(_))));
    }
}

#[test]
fn a_withheld_tax_is_negative() {
    let taxes = [tax(1, Percent(dec("10"))), tax(2, Percent(dec("-3.3")))];
    check(line("1000", "1", &taxes), "1000 + 100 + -33 = 1067");
}

#[test]
fn a_group_stands_for_its_taxes() {
    let ten = compounding(tax(1, Percent(dec("10"))));
    let five = tax(2, Percent(dec("5")));
    let group = tax(9, Group(vec![five.clone(), ten]));
    check(
        line("100", "1", std::slice::from_ref(&group)),
        "100 + 10 + 5.5 = 115.5",
    );

    let nested = [tax(10, Group(vec![group.clone()]))];
    let twice = [group, five];
    for taxes in [&nested[..], &twice[..]] {
        let result = compute(&[line("1", "1", taxes)], Rounding::PerLine, dec("0.01"));
        assert!(matches!(result, Err(Error::Invalid(_))));
    }
}

#[test]
fn the_discount_is_not_rounded_by_itself() {
    let mut discounted = line("9.99", "3", &[tax(1, Percent(dec("15")))]);
    discounted.discount = dec("33.33");
    check(discounted, "19.98 + 3 = 22.98");
    let mut discounted = line("10.05", "10", &[]);
    discounted.discount = dec("15");
    check(discounted, "85.43 +  = 85.43");
}

#[cfg(test)]
fn both_ways(line: Line, count: usize, step: &str) -> [String; 2] {
    let lines = vec![line; count];
    [Rounding::PerLine, Rounding::PerDocument]
        .map(|rounding| show(&compute(&lines, rounding, dec(step)).unwrap()))
}

#[test]
fn rounding_per_line_and_per_document_differ() {
    let on_top = |rate: &str| tax(1, Percent(dec(rate)));
    let cases = [
        (line("10.03", "1", &[on_top("21")]), 3, "0.01"),
        (line("21.53", "1", &[included(on_top("21"))]), 2, "0.01"),
        (line("1005", "1", &[on_top("10")]), 3, "1"),
        (line("12.12", "12.12", &[on_top("23")]), 2, "0.01"),
    ];
    let expected = [
        ["30.09 + 6.33 = 36.42", "30.09 + 6.32 = 36.41"],
        ["35.58 + 7.48 = 43.06", "35.59 + 7.47 = 43.06"],
        ["3015 + 303 = 3318", "3015 + 302 = 3317"],
        ["293.78 + 67.56 = 361.34", "293.79 + 67.57 = 361.36"],
    ];
    for ((line, count, step), expected) in cases.into_iter().zip(expected) {
        assert_eq!(both_ways(line, count, step), expected);
    }
}

#[test]
fn a_missing_unit_is_taken_from_the_largest_line() {
    let lines = vec![line("10.03", "1", &[tax(1, Percent(dec("21")))]); 3];
    let document = compute(&lines, Rounding::PerDocument, dec("0.01")).unwrap();
    let taxes: Vec<String> = document
        .lines
        .iter()
        .map(|line| format!("{} {}", line.tax, line.total))
        .collect();
    assert_eq!(taxes, ["2.1 12.13", "2.11 12.14", "2.11 12.14"]);
}

#[test]
fn an_exact_amount_is_left_alone() {
    let on_top = tax(1, Percent(dec("10")));
    let totals = |lines: &[Line]| -> Vec<String> {
        let document = compute(lines, Rounding::PerDocument, Dec::ONE).unwrap();
        let lines = document.lines.iter();
        lines
            .map(|line| format!("{} + {}", line.untaxed, line.tax))
            .collect()
    };

    // With the tax in the prices, each line comes to its price, and a line without tax is not touched.
    let held = line("1005", "1", &[included(on_top.clone())]);
    let free = line("5000", "1", &[]);
    assert_eq!(
        totals(&[held.clone(), held.clone(), held, free.clone()]),
        ["913 + 92", "914 + 91", "914 + 91", "5000 + 0"]
    );

    let mut reduced = line("1010", "1", &[on_top]);
    reduced.discount = dec("5");
    assert_eq!(
        totals(&[reduced.clone(), reduced, free]),
        ["959 + 96", "960 + 96", "5000 + 0"]
    );
}

#[test]
fn an_exact_half_goes_up() {
    // The included taxes are 0.05 / 6 each, so together exactly 0.025, which no decimal fraction adds up to.
    let lines = vec![line("0.05", "1", &[included(tax(1, Percent(dec("20"))))]); 3];
    let document = compute(&lines, Rounding::PerDocument, dec("0.01")).unwrap();
    assert_eq!(show(&document), "0.12 + 0.03 = 0.15");
}

#[test]
fn only_a_tax_on_top_gives_up_the_sum_of_the_prices() {
    let held = included(tax(1, Percent(dec("20"))));
    let with = |rate: &str| {
        let lines = vec![line("0.05", "1", &[held.clone(), tax(2, Percent(dec(rate)))]); 3];
        show(&compute(&lines, Rounding::PerDocument, dec("0.01")).unwrap())
    };
    assert_eq!(with("0"), "0.12 + 0.03 + 0 = 0.15");
    assert_eq!(with("1"), "0.13 + 0.03 + 0 = 0.16");
}

#[test]
fn the_base_of_a_tax_holds_the_taxes_below_it() {
    let taxes = [
        compounding(tax(1, Percent(dec("10")))),
        tax(2, Percent(dec("20"))),
        unaffected(tax(3, Percent(dec("5")))),
    ];
    let lines = [line("100", "1", &taxes), line("50", "1", &taxes)];
    let document = compute(&lines, Rounding::PerDocument, dec("0.01")).unwrap();
    let bases: Vec<Dec> = document.taxes.iter().map(|share| share.base).collect();
    assert_eq!(bases, [dec("150"), dec("165"), dec("150")]);
}

#[test]
fn an_empty_document_is_zero() {
    let document = compute(&[], Rounding::PerDocument, dec("0.01")).unwrap();
    assert_eq!(show(&document), "0 +  = 0");
}

#[test]
fn bad_input_is_an_error() {
    let lines = [line("1", "1", &[])];
    for step in ["0", "-0.01"] {
        let result = compute(&lines, Rounding::PerLine, dec(step));
        assert!(matches!(result, Err(Error::Invalid(_))));
    }
    let huge = [line("999999999999999", "2", &[])];
    let result = compute(&huge, Rounding::PerDocument, Dec::ONE);
    assert_eq!(result, Err(Error::Overflow));
}

//! Rounding, currencies and allocation. Examples of docs/analysis/partner-product.md 1.1 and 3.4, account.md 4.5 and 5.

use mbase::{Dec, Error};
use mcalc::money::{convert, convert_all, digits, percent_of, round};
use mcalc::share::allocate;

#[cfg(test)]
fn dec(text: &str) -> Dec {
    Dec::parse(text).unwrap()
}

#[cfg(test)]
fn decs(texts: &[&str]) -> Vec<Dec> {
    texts.iter().map(|text| dec(text)).collect()
}

#[test]
fn halves_go_away_from_zero() {
    let cases = [
        ("2.675", "0.01", "2.68"),
        ("-2.675", "0.01", "-2.68"),
        ("1.005", "0.01", "1.01"),
        ("12.345", "0.05", "12.35"),
        ("1.3", "0.5", "1.5"),
        ("457.5", "5", "460"),
        ("23.92", "0.05", "23.9"),
        ("1234.5", "1", "1235"),
    ];
    for (amount, step, expected) in cases {
        assert_eq!(round(dec(amount), dec(step)), Ok(dec(expected)), "{amount}");
    }
}

#[test]
fn a_percentage_is_rounded_once() {
    assert_eq!(
        percent_of(dec("6.6"), dec("17.5"), dec("0.01")),
        Ok(dec("1.16"))
    );
    assert_eq!(
        percent_of(dec("-50"), dec("0.01"), dec("0.01")),
        Ok(dec("-0.01"))
    );
}

#[test]
fn currencies_convert_into_the_step_of_the_target() {
    let cases = [
        ("100", "1", "1.3388", "0.01", "133.88"),
        ("100", "1.3388", "1", "0.01", "74.69"),
        ("19.99", "1", "133.62", "1", "2671"),
        ("100", "1.3388", "133.62", "1", "9981"),
        ("5.5", "1.3", "1.3", "1", "6"),
    ];
    for (amount, from, to, step, expected) in cases {
        let converted = convert(dec(amount), dec(from), dec(to), dec(step));
        assert_eq!(converted, Ok(dec(expected)), "{amount} {from} {to}");
    }
    let result = convert(Dec::ONE, Dec::ZERO, Dec::ONE, Dec::ONE);
    assert!(matches!(result, Err(Error::Invalid(_))));
}

#[test]
fn a_foreign_document_still_adds_up_in_the_currency_of_the_company() {
    let cases: [(&[&str], &str, &str, &[&str]); 4] = [
        (
            &["33.33", "66.67", "3.33", "4.67"],
            "1.3",
            "0.01",
            &["25.64", "51.29", "2.56", "3.59"],
        ),
        // A line that takes away stays below zero, whatever the total.
        (&["130", "-80"], "0.5", "1", &["260", "-160"]),
        (&["130000", "-129990"], "1300", "0.01", &["100", "-99.99"]),
        // A whole entry, debits less credits.
        (
            &["1", "1", "1", "-3"],
            "3",
            "0.01",
            &["0.34", "0.33", "0.33", "-1"],
        ),
    ];
    for (amounts, rate, step, expected) in cases {
        let converted = convert_all(&decs(amounts), dec(rate), Dec::ONE, dec(step));
        assert_eq!(converted, Ok(decs(expected)), "{amounts:?}");
    }
}

#[test]
fn digits_show_every_step() {
    let cases = [
        ("0.01", 2),
        ("0.05", 2),
        ("0.25", 2),
        ("0.5", 1),
        ("0.001", 3),
    ];
    for (step, expected) in cases {
        assert_eq!(digits(dec(step)), expected, "{step}");
    }
    assert_eq!([digits(Dec::ONE), digits(Dec::from(10))], [0, 0]);
    assert_eq!(digits(dec("0.000001")), 6);
}

#[test]
fn no_unit_is_lost() {
    let cases: [(&str, &[&str], &[&str]); 7] = [
        ("0.05", &["1", "1", "1"], &["0.02", "0.02", "0.01"]),
        ("-0.02", &["50", "30", "20"], &["-0.01", "-0.01", "0"]),
        ("-0.02", &["20", "50", "30"], &["0", "-0.01", "-0.01"]),
        ("0.01", &["0", "-2", "0"], &["0", "0.01", "0"]),
        ("0", &["1", "-1"], &["0", "0"]),
        ("0.03", &["0", "0"], &["0.02", "0.01"]),
        ("0", &["3", "4"], &["0", "0"]),
    ];
    for (total, weights, expected) in cases {
        let parts = allocate(dec(total), &decs(weights), dec("0.01"));
        assert_eq!(parts, Ok(decs(expected)), "{total} over {weights:?}");
    }
    assert_eq!(allocate(Dec::ZERO, &[], Dec::ONE), Ok(Vec::new()));
}

#[test]
fn parts_add_up_whatever_the_weights() {
    let step = dec("0.05");
    for seed in 1..300 {
        let total = Dec::from(seed * 7919 % 1000 - 500).mul(step).unwrap();
        let weights: Vec<Dec> = (1..=seed % 9 + 1)
            .map(|index| dec(&format!("{}.{:02}", seed * index % 97, index * 37 % 100)))
            .collect();
        let parts = allocate(total, &weights, step).unwrap();
        assert_eq!(Dec::sum(&parts), Ok(total));
        for part in parts {
            assert_eq!(round(part, step), Ok(part));
        }
    }
}

#[test]
fn a_part_is_the_share_of_its_weight() {
    // 100.5 each: nobody pays for the rounding of the others.
    let parts = allocate(Dec::from(10_050), &[Dec::ONE; 100], Dec::ONE).unwrap();
    assert!(
        parts
            .iter()
            .all(|part| [100, 101].map(Dec::from).contains(part))
    );

    // A weight below zero takes away.
    let cases: [(&str, &[&str], &[&str]); 3] = [
        ("8", &["100", "-20"], &["10", "-2"]),
        ("-130", &["100", "-50"], &["-260", "130"]),
        ("10", &["1", "-2", "4"], &["3", "-7", "14"]),
    ];
    for (total, weights, expected) in cases {
        let parts = allocate(dec(total), &decs(weights), Dec::ONE);
        assert_eq!(parts, Ok(decs(expected)), "{total} over {weights:?}");
    }
}

#[test]
fn an_amount_that_cannot_be_divided_is_an_error() {
    let refused = [
        allocate(Dec::ONE, &decs(&["1", "-1"]), Dec::ONE),
        allocate(Dec::ONE, &[], Dec::ONE),
        allocate(dec("0.005"), &[Dec::ONE], dec("0.01")),
        allocate(Dec::ONE, &[Dec::ONE], Dec::ZERO),
    ];
    for result in refused {
        assert!(matches!(result, Err(Error::Invalid(_))));
    }
}

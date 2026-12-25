use mbase::{Dec, Error, Round, div_round};

// Clippy allows `unwrap` in a helper only if it is marked as test code.
#[cfg(test)]
fn dec(text: &str) -> Dec {
    Dec::parse(text).unwrap()
}

const LARGEST: &str = "999999999999999.999999";

#[test]
fn parse_and_display_drop_needless_zeros() {
    for (text, shown) in [
        ("0", "0"),
        ("-0", "0"),
        ("-0.000000", "0"),
        ("1234.50", "1234.5"),
        ("0007", "7"),
        (".5", "0.5"),
        ("5.", "5"),
        ("-0.000001", "-0.000001"),
        ("1.1000000000", "1.1"),
        (LARGEST, LARGEST),
        ("-999999999999999.999999", "-999999999999999.999999"),
    ] {
        assert_eq!(dec(text).to_string(), shown, "{text}");
    }
}

#[test]
fn parse_refuses_what_is_not_a_plain_decimal() {
    for text in [
        "", "-", ".", "-.", "+1", " 1", "1 ", "1,000", "1e3", "1.2.3", "--1", "0x10", "１", "1-",
        "NaN", "-1.-2",
    ] {
        assert!(matches!(Dec::parse(text), Err(Error::Invalid(_))), "{text}");
    }
    assert!(matches!(Dec::parse("0.1234567"), Err(Error::Invalid(_))));
    assert!(matches!(
        Dec::parse(&format!("0.{}", "3".repeat(60))),
        Err(Error::Invalid(_))
    ));
}

#[test]
fn values_of_ten_to_the_fifteenth_overflow() {
    assert_eq!(Dec::parse("1000000000000000"), Err(Error::Overflow));
    assert_eq!(Dec::parse("-1000000000000000"), Err(Error::Overflow));
    assert_eq!(Dec::parse(&"9".repeat(100)), Err(Error::Overflow));
    assert_eq!(Dec::from_int(1_000_000_000_000_000), Err(Error::Overflow));
    assert_eq!(Dec::from_int(i64::MIN), Err(Error::Overflow));
    assert_eq!(
        Dec::from_int(-999_999_999_999_999).unwrap().to_string(),
        "-999999999999999"
    );
    assert_eq!(Dec::from_raw(i128::MIN), Err(Error::Overflow));

    let largest = dec(LARGEST);
    assert_eq!(largest.add(dec("0.000001")), Err(Error::Overflow));
    assert_eq!(
        largest.neg().unwrap().sub(dec("0.000001")),
        Err(Error::Overflow)
    );
    assert_eq!(largest.mul(largest), Err(Error::Overflow));
    assert_eq!(largest.div(dec("0.5")), Err(Error::Overflow));
    assert_eq!(largest.round_digits(2), Err(Error::Overflow));
    assert_eq!(largest.neg().unwrap().abs().unwrap(), largest);
}

#[test]
fn dividing_by_zero_is_refused() {
    assert!(matches!(Dec::ONE.div(Dec::ZERO), Err(Error::Invalid(_))));
    assert!(matches!(
        Dec::ONE.mul_div(Dec::ONE, Dec::ZERO),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        Dec::ONE.round_step(Dec::ZERO, Round::Up),
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        Dec::ONE.round_step(dec("-0.01"), Round::Up),
        Err(Error::Invalid(_))
    ));
}

#[test]
fn every_mode_rounds_by_magnitude() {
    let inputs = [
        "0.5", "1.5", "2.5", "-2.5", "1.2", "-1.2", "1.8", "-1.8", "3",
    ];
    for (mode, expected) in [
        (
            Round::HalfUp,
            ["1", "2", "3", "-3", "1", "-1", "2", "-2", "3"],
        ),
        (
            Round::HalfDown,
            ["0", "1", "2", "-2", "1", "-1", "2", "-2", "3"],
        ),
        (
            Round::HalfEven,
            ["0", "2", "2", "-2", "1", "-1", "2", "-2", "3"],
        ),
        (Round::Up, ["1", "2", "3", "-3", "2", "-2", "2", "-2", "3"]),
        (
            Round::Down,
            ["0", "1", "2", "-2", "1", "-1", "1", "-1", "3"],
        ),
    ] {
        let rounded = inputs.map(|text| dec(text).round_step(Dec::ONE, mode).unwrap().to_string());
        assert_eq!(rounded, expected, "{mode:?}");
    }
}

#[test]
fn rounds_to_a_step() {
    for (value, step, mode, expected) in [
        ("2.675", "0.01", Round::HalfUp, "2.68"),
        ("-2.675", "0.01", Round::HalfUp, "-2.68"),
        ("1.005", "0.01", Round::HalfUp, "1.01"),
        ("12.345", "0.05", Round::HalfUp, "12.35"),
        ("23.92", "0.05", Round::HalfUp, "23.9"),
        ("457.5", "5", Round::HalfUp, "460"),
        ("8.175", "0.001", Round::Up, "8.175"),
        ("1.200001", "0.01", Round::Up, "1.21"),
        ("20", "6", Round::Up, "24"),
        ("20", "6", Round::Down, "18"),
    ] {
        assert_eq!(
            dec(value).round_step(dec(step), mode).unwrap().to_string(),
            expected,
            "{value} by {step}"
        );
    }
}

#[test]
fn rounding_is_stable_once_done() {
    for text in ["2.675", "-0.015", "10.049999"] {
        let once = dec(text).round_digits(2).unwrap();
        assert_eq!(once.round_digits(2).unwrap(), once);
        assert_eq!(dec(text).round_digits(6).unwrap(), dec(text));
        assert_eq!(dec(text).round_digits(9).unwrap(), dec(text));
    }
}

#[test]
fn mul_div_rounds_once() {
    // 10 / 3 * 3 loses a digit in two steps and none in one.
    assert_eq!(
        dec("10")
            .div(dec("3"))
            .unwrap()
            .mul(dec("3"))
            .unwrap()
            .to_string(),
        "9.999999"
    );
    assert_eq!(
        dec("10").mul_div(dec("3"), dec("3")).unwrap().to_string(),
        "10"
    );
    assert_eq!(
        dec("90").mul_div(Dec::ONE, dec("60")).unwrap().to_string(),
        "1.5"
    );
}

#[test]
fn div_round_covers_the_ends_of_i128() {
    assert_eq!(
        div_round(i128::MIN, -1, Round::HalfUp),
        Err(Error::Overflow)
    );
    assert_eq!(div_round(i128::MIN, i128::MIN, Round::HalfUp), Ok(1));
    assert_eq!(div_round(i128::MAX, i128::MIN, Round::HalfUp), Ok(-1));
    assert_eq!(div_round(i128::MAX, 2, Round::Down), Ok(i128::MAX / 2));
    assert_eq!(div_round(1, i128::MIN, Round::Up), Ok(-1));
    assert_eq!(div_round(-7, -2, Round::HalfUp), Ok(4));
}

#[test]
fn fixed_and_grouped_show_a_set_number_of_digits() {
    assert_eq!(dec("1234.5").fixed(2), "1234.50");
    assert_eq!(dec("1234.5").fixed(0), "1235");
    assert_eq!(dec("-0.004").fixed(2), "0.00");
    assert_eq!(dec("-0.005").fixed(2), "-0.01");
    assert_eq!(dec(LARGEST).fixed(0), "1000000000000000");
    assert_eq!(dec(LARGEST).grouped(2), "1,000,000,000,000,000.00");
    assert_eq!(dec("999").grouped(0), "999");
    assert_eq!(dec("-1234567.891").grouped(1), "-1,234,567.9");
    assert_eq!(dec("1").fixed(usize::MAX), "1.000000");
}

#[test]
fn shown_is_exact_and_easy_to_read() {
    for (value, wanted) in [
        ("0", "0"),
        ("1234.5", "1,234.5"),
        ("-1234567.000001", "-1,234,567.000001"),
        ("100", "100"),
        ("1000.10", "1,000.1"),
    ] {
        assert_eq!(dec(value).shown(), wanted);
    }
}

#[test]
fn sum_adds_all_and_overflows() {
    assert_eq!(Dec::sum(&[]).unwrap(), Dec::ZERO);
    assert_eq!(
        Dec::sum(&[dec("0.1"), dec("0.2"), dec("-0.3")]).unwrap(),
        Dec::ZERO
    );
    assert_eq!(
        Dec::sum(&[dec(LARGEST), Dec::ONE, Dec::ONE.neg().unwrap()]),
        Err(Error::Overflow)
    );
}

#[test]
fn order_follows_the_value() {
    let mut values = [dec("10"), dec("-10"), dec("9.5"), dec("0")];
    values.sort();
    assert_eq!(
        values.map(|value| value.to_string()),
        ["-10", "0", "9.5", "10"]
    );
    assert_eq!(Dec::from(-3).to_string(), "-3");
}

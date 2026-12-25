//! Units, with the examples of docs/analysis/partner-product.md 2 and purchase-stock.md 9.

use mbase::{Dec, Error, Round};
use mcalc::unit::{Unit, convert, convert_price, whole_packs};

#[cfg(test)]
fn dec(text: &str) -> Dec {
    Dec::parse(text).unwrap()
}

#[cfg(test)]
fn unit(id: i64, root: i64, size: &str, per: &str) -> Unit {
    Unit {
        id,
        root,
        size: dec(size),
        per: dec(per),
    }
}

#[test]
fn quantities() {
    let (gram, kilo, ton) = (
        unit(1, 1, "1", "1"),
        unit(2, 1, "1000", "1"),
        unit(3, 1, "1000000", "1"),
    );
    let (piece, dozen) = (unit(4, 4, "1", "1"), unit(5, 4, "12", "1"));
    let (hour, minute) = (unit(6, 6, "1", "1"), unit(7, 6, "1", "60"));
    let cases = [
        ("1020000", &gram, &ton, Round::HalfUp, "1.02"),
        ("1234", &gram, &kilo, Round::Up, "1.24"),
        ("1234", &gram, &kilo, Round::HalfUp, "1.23"),
        ("7", &piece, &dozen, Round::Up, "0.59"),
        ("-7", &piece, &dozen, Round::Up, "-0.59"),
        ("7", &piece, &dozen, Round::Down, "0.58"),
        ("10", &piece, &dozen, Round::HalfUp, "0.83"),
        ("10", &piece, &dozen, Round::Up, "0.84"),
        ("0.58", &dozen, &piece, Round::HalfUp, "6.96"),
        ("90", &minute, &hour, Round::Up, "1.5"),
        ("1.5", &hour, &minute, Round::Up, "90"),
    ];
    for (quantity, from, to, mode, expected) in cases {
        let converted = convert(dec(quantity), from, to, dec("0.01"), mode);
        assert_eq!(converted, Ok(dec(expected)), "{quantity} {mode:?}");
    }
}

#[test]
fn halves_go_where_the_mode_says() {
    let (piece, dozen) = (unit(4, 4, "1", "1"), unit(5, 4, "12", "1"));
    let cases = [
        ("5", ["0", "0", "0"]),
        ("6", ["1", "0", "0"]),
        ("7", ["1", "1", "1"]),
        ("18", ["2", "2", "1"]),
    ];
    for (quantity, expected) in cases {
        let rounded = [Round::HalfUp, Round::HalfEven, Round::HalfDown]
            .map(|mode| convert(dec(quantity), &piece, &dozen, Dec::ONE, mode));
        assert_eq!(rounded, expected.map(|text| Ok(dec(text))), "{quantity}");
    }
}

#[test]
fn a_price_goes_the_other_way() {
    let (gram, ton) = (unit(1, 1, "1", "1"), unit(3, 1, "1000000", "1"));
    assert_eq!(convert_price(dec("2"), &gram, &ton), Ok(dec("2000000")));
    let (piece, dozen) = (unit(4, 4, "1", "1"), unit(5, 4, "12", "1"));
    assert_eq!(convert_price(dec("10"), &piece, &dozen), Ok(dec("120")));
    assert_eq!(
        convert_price(dec("10"), &dozen, &piece),
        Ok(dec("0.833333"))
    );
}

#[test]
fn packs_are_whole() {
    let (piece, six) = (unit(4, 4, "1", "1"), unit(8, 4, "6", "1"));
    let cases = [
        ("20", Round::HalfUp, "18"),
        ("20", Round::Up, "24"),
        ("20", Round::Down, "18"),
        ("17", Round::Up, "18"),
        ("18", Round::Up, "18"),
    ];
    for (quantity, mode, expected) in cases {
        let packed = whole_packs(dec(quantity), &piece, &six, mode);
        assert_eq!(packed, Ok(dec(expected)), "{quantity} {mode:?}");
    }
    // A unit is not a pack of itself, so 2.5 kg can be bought by the kilogram.
    for mode in [Round::Up, Round::HalfUp, Round::Down] {
        let same = whole_packs(dec("2.5"), &six, &six, mode);
        assert_eq!(same, Ok(dec("2.5")), "{mode:?}");
    }
}

#[test]
fn only_units_of_one_root_convert() {
    let (gram, piece) = (unit(1, 1, "1", "1"), unit(4, 4, "1", "1"));
    let broken = unit(9, 4, "0", "1");
    let refused = [
        convert(Dec::ONE, &gram, &piece, Dec::ONE, Round::Up),
        convert(Dec::ONE, &piece, &broken, Dec::ONE, Round::Up),
        convert_price(Dec::ONE, &gram, &piece),
        whole_packs(Dec::ONE, &gram, &piece, Round::Up),
    ];
    for result in refused {
        assert!(matches!(result, Err(Error::Invalid(_))));
    }
}

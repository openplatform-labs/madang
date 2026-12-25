//! The moving average, with the examples of docs/analysis/purchase-stock.md 9 and partner-product.md 7.3.

use mbase::{Dec, Error};
use mcalc::cost::{Stock, issue, receive};

#[cfg(test)]
fn dec(text: &str) -> Dec {
    Dec::parse(text).unwrap()
}

#[cfg(test)]
fn stock(quantity: &str, value: &str, cost: &str) -> Stock {
    Stock {
        quantity: dec(quantity),
        value: dec(value),
        cost: dec(cost),
    }
}

/// Receives, checks that there is nothing to correct, and gives the new stock.
#[cfg(test)]
fn plus(stock: Stock, quantity: &str, value: &str) -> Stock {
    let received = receive(&stock, dec(quantity), dec(value), dec("0.01")).unwrap();
    assert_eq!(received.correction, Dec::ZERO);
    received.stock
}

/// Issues, checks the value that went out, and gives the new stock.
#[cfg(test)]
fn minus(stock: Stock, quantity: &str, value: &str) -> Stock {
    let issued = issue(&stock, dec(quantity), dec("0.01")).unwrap();
    assert_eq!(issued.value, dec(value));
    issued.stock
}

#[test]
fn the_average_moves_with_receipts_only() {
    let start = plus(stock("0", "0", "0"), "60", "900");
    let full = plus(start, "140", "2170");
    assert_eq!(full, stock("200", "3070", "15.35"));
    let low = minus(full, "190", "2916.5");
    assert_eq!(low, stock("10", "153.5", "15.35"));
    let more = plus(low, "70", "1120");
    assert_eq!(more, stock("80", "1273.5", "15.91875"));
    let fifty = minus(more, "30", "477.56");
    assert_eq!(minus(fifty, "50", "795.94"), stock("0", "0", "15.91875"));

    let mixed = plus(stock("10", "50", "5"), "8", "72");
    assert_eq!(mixed, stock("18", "122", "6.777778"));
}

#[test]
fn the_last_unit_takes_what_rounding_left() {
    let mut left = plus(stock("0", "0", "0"), "3", "100");
    let mut out = Vec::new();
    while left.quantity.is_positive() {
        let issued = issue(&left, Dec::ONE, dec("0.01")).unwrap();
        out.push(issued.value);
        left = issued.stock;
    }
    assert_eq!(out, [dec("33.33"), dec("33.34"), dec("33.33")]);
    assert_eq!(left.value, Dec::ZERO);
}

#[test]
fn a_shortage_is_corrected_by_the_next_receipt() {
    let short = minus(stock("2", "20", "10"), "5", "50");
    assert_eq!(short, stock("-3", "-30", "10"));

    let received = receive(&short, dec("8"), dec("96"), dec("0.01")).unwrap();
    assert_eq!(received.stock, stock("5", "60", "12"));
    // Three units went out at 10 and turned out to cost 12.
    assert_eq!(received.correction, dec("6"));

    let still_short = receive(&short, dec("1"), dec("12"), dec("0.01")).unwrap();
    assert_eq!(still_short.stock, stock("-2", "-24", "12"));
    assert_eq!(still_short.correction, dec("6"));
}

#[test]
fn goods_that_were_free_have_no_value() {
    let free = plus(stock("0", "0", "7"), "4", "0");
    assert_eq!(free, stock("4", "0", "0"));
    assert_eq!(minus(free, "1", "0"), stock("3", "0", "0"));
}

#[test]
fn a_quantity_must_be_above_zero() {
    let stock = stock("1", "1", "1");
    for quantity in [Dec::ZERO, dec("-1")] {
        let received = receive(&stock, quantity, Dec::ONE, Dec::ONE);
        assert!(matches!(received, Err(Error::Invalid(_))));
        let issued = issue(&stock, quantity, Dec::ONE);
        assert!(matches!(issued, Err(Error::Invalid(_))));
    }
}

//! Vendor prices: docs/analysis/partner-product.md 8 and purchase-stock.md 9.

use mbase::{Date, Dec};
use mcalc::unit::Unit;
use mcalc::vendor::{Need, Offer, choose};

#[cfg(test)]
fn dec(text: &str) -> Dec {
    Dec::parse(text).unwrap()
}

#[cfg(test)]
fn date(text: &str) -> Date {
    Date::parse(text).unwrap()
}

fn pieces(id: i64, count: i32) -> Unit {
    Unit {
        id,
        root: 1,
        size: Dec::from(count),
        per: Dec::ONE,
    }
}

#[cfg(test)]
fn offer(id: i64, vendor: i64, price: &str) -> Offer {
    Offer {
        id,
        vendor,
        variant: None,
        sequence: 1,
        min_quantity: Dec::ZERO,
        price: dec(price),
        discount: Dec::ZERO,
        unit: pieces(1, 1),
        rate: Dec::ONE,
        start: None,
        end: None,
    }
}

#[cfg(test)]
fn need(quantity: &str) -> Need {
    Need {
        vendor: None,
        variant: 11,
        quantity: dec(quantity),
        unit: pieces(1, 1),
        date: date("2026-06-15"),
    }
}

/// The chosen offer, however the offers are ordered.
#[cfg(test)]
fn chosen(offers: &[Offer], need: &Need) -> Option<i64> {
    let mut reversed = offers.to_vec();
    reversed.reverse();
    let id = choose(offers, need).unwrap().map(|offer| offer.id);
    assert_eq!(choose(&reversed, need).unwrap().map(|offer| offer.id), id);
    id
}

#[test]
fn a_price_is_per_unit_after_the_discount() {
    let dozen = Offer {
        discount: dec("10"),
        unit: pieces(2, 12),
        ..offer(1, 1, "60")
    };
    assert_eq!(dozen.price_for(&pieces(1, 1)), Ok(dec("4.5")));
    let foreign = Offer {
        rate: dec("1.25"),
        ..dozen
    };
    assert_eq!(foreign.price_for(&pieces(1, 1)), Ok(dec("3.6")));
}

#[test]
fn the_first_vendor_goes_before_the_cheapest() {
    let first = offer(1, 1, "10");
    let cheap = Offer {
        sequence: 2,
        ..offer(2, 2, "5")
    };
    let offers = [cheap, first];
    assert_eq!(chosen(&offers, &need("1")), Some(1));
    let named = Need {
        vendor: Some(2),
        ..need("1")
    };
    assert_eq!(chosen(&offers, &named), Some(2));
    let unknown = Need {
        vendor: Some(3),
        ..need("1")
    };
    assert_eq!(chosen(&offers, &unknown), None);
}

#[test]
fn vendors_that_are_equally_first_compare_minimum_then_price() {
    let large = Offer {
        min_quantity: dec("10"),
        ..offer(3, 3, "9")
    };
    let offers = [offer(1, 1, "6"), offer(2, 2, "5"), large];
    assert_eq!(chosen(&offers, &need("9")), Some(2));
    assert_eq!(chosen(&offers, &need("10")), Some(3));
}

#[test]
fn a_vendor_gives_the_best_price_for_the_quantity() {
    let from = |id: i64, quantity: &str, price: &str| Offer {
        min_quantity: dec(quantity),
        ..offer(id, 1, price)
    };
    let offers = [
        from(1, "1", "10"),
        from(2, "10", "9"),
        from(3, "100", "9.5"),
    ];
    assert_eq!(chosen(&offers, &need("0.5")), None);
    assert_eq!(chosen(&offers, &need("9.99")), Some(1));
    assert_eq!(chosen(&offers, &need("10")), Some(2));
    // The cheapest, even though another one has a larger minimum.
    assert_eq!(chosen(&offers, &need("100")), Some(2));
    let same = [offer(5, 1, "9"), offer(4, 1, "9")];
    assert_eq!(chosen(&same, &need("1")), Some(4));
}

#[test]
fn a_minimum_is_in_the_unit_of_the_offer() {
    let offers = [Offer {
        min_quantity: dec("2"),
        unit: pieces(2, 12),
        ..offer(1, 1, "60")
    }];
    assert_eq!(chosen(&offers, &need("24")), Some(1));
    assert_eq!(chosen(&offers, &need("23.99")), None);
}

#[test]
fn offers_can_be_for_a_variant_or_a_period() {
    let other = Offer {
        variant: Some(12),
        ..offer(1, 1, "1")
    };
    let own = Offer {
        variant: Some(11),
        ..offer(2, 1, "2")
    };
    let past = Offer {
        end: Some(date("2026-06-14")),
        ..offer(3, 1, "1")
    };
    let future = Offer {
        start: Some(date("2026-06-16")),
        ..offer(4, 1, "1")
    };
    let today = Offer {
        start: Some(date("2026-06-15")),
        end: Some(date("2026-06-15")),
        ..offer(5, 1, "3")
    };
    assert_eq!(
        chosen(&[other.clone(), own, past.clone()], &need("1")),
        Some(2)
    );
    assert_eq!(chosen(&[other, past, future, today], &need("1")), Some(5));
}

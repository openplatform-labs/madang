//! Price lists, with the examples of docs/analysis/partner-product.md 9.

use mbase::{Date, Dec, Error, Res};
use mcalc::price::{Adjustment, Base, Formula, Item, Order, Price, Pricelist, Rule, Scope, price};
use mcalc::unit::Unit;

#[cfg(test)]
fn dec(text: &str) -> Dec {
    Dec::parse(text).unwrap()
}

#[cfg(test)]
fn date(text: &str) -> Date {
    Date::parse(text).unwrap()
}

#[cfg(test)]
fn unit(id: i64, size: &str) -> Unit {
    Unit {
        id,
        root: 1,
        size: dec(size),
        per: Dec::ONE,
    }
}

/// Variant 11 of product 10 in category 3, which is in 2, which is in 1.
#[cfg(test)]
fn item(list_price: &str) -> Item {
    Item {
        variant: 11,
        product: 10,
        categories: vec![3, 2, 1],
        unit: unit(1, "1"),
        list_price: dec(list_price),
        extra: Dec::ZERO,
        cost: Dec::ZERO,
    }
}

#[cfg(test)]
fn order(quantity: &str, unit: Unit) -> Order {
    Order {
        quantity: dec(quantity),
        unit,
        date: date("2026-06-15"),
    }
}

fn rule(id: i64, scope: Scope, formula: Formula) -> Rule {
    Rule {
        id,
        scope,
        unit: None,
        min_quantity: Dec::ZERO,
        start: None,
        end: None,
        formula,
    }
}

#[cfg(test)]
fn discount(percent: &str) -> Adjustment {
    Adjustment {
        base: Base::ListPrice,
        discount: dec(percent),
        round: None,
        surcharge: Dec::ZERO,
        min_margin: None,
        max_margin: None,
    }
}

fn list(id: i64, rules: Vec<Rule>) -> Pricelist {
    Pricelist {
        id,
        rate: Dec::ONE,
        rules,
    }
}

/// The price of one piece with a single rule for everything.
#[cfg(test)]
fn adjusted(item: &Item, adjustment: Adjustment) -> Price {
    let formula = Formula::Adjusted(adjustment);
    let lists = [list(1, vec![rule(1, Scope::All, formula)])];
    price(&lists, 1, item, &order("1", item.unit)).unwrap()
}

#[test]
fn adjustments() {
    let plain = discount("5");
    assert_eq!(adjusted(&item("1000"), plain).price, dec("950"));
    let floor = Adjustment {
        min_margin: Some(dec("10")),
        ..plain
    };
    assert_eq!(adjusted(&item("1000"), floor).price, dec("1010"));
    let ceiling = Adjustment {
        surcharge: dec("100"),
        max_margin: Some(dec("90")),
        ..discount("0")
    };
    assert_eq!(adjusted(&item("10000"), ceiling).price, dec("10090"));
    let markup = Adjustment {
        base: Base::Cost,
        ..discount("-25")
    };
    let costly = Item {
        cost: dec("80"),
        ..item("500")
    };
    assert_eq!(adjusted(&costly, markup).price, dec("100"));
    let ending = Adjustment {
        round: Some(dec("10")),
        surcharge: dec("-0.01"),
        ..discount("10")
    };
    assert_eq!(adjusted(&item("99.99"), ending).price, dec("89.99"));
}

#[test]
fn a_margin_of_zero_is_a_limit() {
    let never_below_cost = Adjustment {
        base: Base::Cost,
        surcharge: dec("-5"),
        min_margin: Some(Dec::ZERO),
        ..discount("0")
    };
    let item = Item {
        cost: dec("80"),
        ..item("500")
    };
    assert_eq!(adjusted(&item, never_below_cost).price, dec("80"));
}

#[test]
fn a_price_is_rounded_for_the_unit_asked_for() {
    let tens = Adjustment {
        round: Some(dec("10")),
        ..discount("10")
    };
    let lists = [list(1, vec![rule(1, Scope::All, Formula::Adjusted(tens))])];
    let item = item("13");
    let one = price(&lists, 1, &item, &order("1", unit(1, "1"))).unwrap();
    assert_eq!(one.price, dec("10"));
    let dozen = price(&lists, 1, &item, &order("1", unit(2, "12"))).unwrap();
    assert_eq!(dozen.price, dec("140"));
}

#[test]
fn a_rule_counts_in_the_unit_of_the_product() {
    let ton = Item {
        unit: unit(3, "1000000"),
        ..item("100")
    };
    let cheaper = Adjustment {
        surcharge: dec("-10"),
        ..discount("0")
    };
    let from_three = Rule {
        min_quantity: dec("3"),
        ..rule(1, Scope::All, Formula::Adjusted(cheaper))
    };
    let lists = [list(1, vec![from_three])];
    let kilos = |quantity: &str| price(&lists, 1, &ton, &order(quantity, unit(2, "1000"))).unwrap();
    assert_eq!(kilos("3500").price, dec("0.09"));
    assert_eq!(kilos("3000").price, dec("0.09"));
    assert_eq!(kilos("2999.9").price, dec("0.1"));
    assert_eq!(kilos("2999.9").rule, None);
}

#[test]
fn a_return_has_the_price_of_the_rule_without_a_minimum() {
    let from_ten = Rule {
        min_quantity: dec("10"),
        ..rule(2, Scope::All, Formula::Fixed(dec("80")))
    };
    let always = rule(1, Scope::All, Formula::Fixed(dec("95")));
    let lists = [list(1, vec![from_ten, always])];
    for (quantity, expected) in [("12", "80"), ("1", "95"), ("0", "95"), ("-1", "95")] {
        let found = price(&lists, 1, &item("100"), &order(quantity, unit(1, "1"))).unwrap();
        assert_eq!(found.price, dec(expected), "{quantity}");
    }
}

#[test]
fn a_rule_for_a_unit_counts_in_that_unit() {
    let dozens = Rule {
        unit: Some(2),
        min_quantity: dec("2"),
        ..rule(1, Scope::All, Formula::Fixed(dec("9")))
    };
    let lists = [list(1, vec![dozens])];
    let item = item("10");
    let of = |quantity: &str, unit: Unit| price(&lists, 1, &item, &order(quantity, unit)).unwrap();
    assert_eq!(of("2", unit(2, "12")).price, dec("108"));
    assert_eq!(of("1", unit(2, "12")).price, dec("120"));
    assert_eq!(of("48", unit(1, "1")).price, dec("10"));
}

#[test]
fn a_fixed_price_leaves_out_the_extra_of_other_variants_only() {
    let item = Item {
        extra: dec("20"),
        ..item("120")
    };
    let fixed = |scope: Scope, amount: &str| {
        let lists = [list(1, vec![rule(1, scope, Formula::Fixed(dec(amount)))])];
        price(&lists, 1, &item, &order("1", item.unit))
            .unwrap()
            .price
    };
    assert_eq!(fixed(Scope::Product(10), "100"), dec("120"));
    assert_eq!(fixed(Scope::Variant(11), "125"), dec("125"));
}

#[test]
fn currencies() {
    let rounded = Adjustment {
        round: Some(dec("100")),
        surcharge: dec("-10"),
        ..discount("10")
    };
    let based = Adjustment {
        base: Base::Pricelist(1),
        ..discount("-10")
    };
    let mut won = list(1, vec![rule(1, Scope::All, Formula::Adjusted(rounded))]);
    won.rate = dec("1385.5");
    let mut back = list(2, vec![rule(2, Scope::All, Formula::Adjusted(based))]);
    back.rate = dec("2");
    let item = item("19.99");
    let order = order("1", item.unit);
    let lists = [won, back];
    assert_eq!(price(&lists, 1, &item, &order).unwrap().price, dec("24890"));
    // 24890 / 1385.5 * 2 * 1.1
    assert_eq!(
        price(&lists, 2, &item, &order).unwrap().price,
        dec("39.522194")
    );
    let no_rule = [Pricelist {
        rules: vec![],
        ..lists[0].clone()
    }];
    assert_eq!(
        price(&no_rule, 1, &item, &order).unwrap().price,
        dec("27696.145")
    );
}

#[test]
fn a_list_can_be_based_on_another() {
    let on = |id: i64, percent: &str| {
        Formula::Adjusted(Adjustment {
            base: Base::Pricelist(id),
            ..discount(percent)
        })
    };
    let lists = [
        list(
            1,
            vec![rule(1, Scope::All, Formula::Adjusted(discount("10")))],
        ),
        list(2, vec![rule(2, Scope::All, on(1, "-5"))]),
        list(3, vec![rule(3, Scope::All, on(1, "50"))]),
        list(4, vec![rule(4, Scope::All, on(5, "1"))]),
        list(5, vec![rule(5, Scope::All, on(4, "1"))]),
        list(6, vec![rule(6, Scope::All, on(7, "1"))]),
    ];
    let item = item("200");
    let of = |id: i64| -> Res<Price> { price(&lists, id, &item, &order("1", item.unit)) };
    let shown = |id: i64| {
        let found = of(id).unwrap();
        (found.full_price, found.discount, found.price)
    };
    assert_eq!(shown(1), (dec("200"), dec("10"), dec("180")));
    // A markup is a price of its own, not a discount to be shown.
    assert_eq!(shown(2), (dec("189"), Dec::ZERO, dec("189")));
    assert_eq!(shown(3), (dec("200"), dec("55"), dec("90")));
    assert_eq!(of(3).unwrap().rule, Some(3));
    assert!(matches!(of(4), Err(Error::Invalid(_))));
    assert!(matches!(of(6), Err(Error::NotFound(_))));
}

#[test]
fn a_discount_does_not_tell_the_cost() {
    let below_cost = Adjustment {
        base: Base::Cost,
        ..discount("10")
    };
    let item = Item {
        cost: dec("80"),
        ..item("500")
    };
    let found = adjusted(&item, below_cost);
    assert_eq!((found.full_price, found.price), (dec("72"), dec("72")));
}

#[test]
fn a_discount_that_saves_nothing_is_not_shown() {
    // Less of a price below zero is a higher price.
    let found = adjusted(&item("-100"), discount("10"));
    assert_eq!(found.price, dec("-90"));
    assert_eq!((found.full_price, found.discount), (dec("-90"), Dec::ZERO));
}

#[test]
fn a_shown_discount_has_two_decimals() {
    let third = adjusted(&item("99"), discount("33.333333"));
    assert_eq!(third.discount, dec("33.33"));
    let free = adjusted(&item("0"), discount("10"));
    assert_eq!(free.discount, Dec::ZERO);
}

/// The rule that applies to an order of 20 pieces, however the rules are ordered.
#[cfg(test)]
fn winner(rules: &[Rule]) -> Option<i64> {
    let item = item("10");
    let order = order("20", item.unit);
    let forward = price(&[list(1, rules.to_vec())], 1, &item, &order).unwrap();
    let mut reversed = rules.to_vec();
    reversed.reverse();
    let backward = price(&[list(1, reversed)], 1, &item, &order).unwrap();
    assert_eq!(forward, backward);
    forward.rule
}

#[test]
fn the_narrowest_rule_wins() {
    let of = |id: i64, scope: Scope, quantity: &str| Rule {
        min_quantity: dec(quantity),
        ..rule(id, scope, Formula::Fixed(Dec::from(id as i32)))
    };
    let everything = of(9, Scope::All, "20");
    let top = of(8, Scope::Category(1), "0");
    let own = of(1, Scope::Category(3), "0");
    let product = of(2, Scope::Product(10), "0");
    let variant = of(3, Scope::Variant(11), "0");
    let others = [
        of(20, Scope::Variant(12), "0"),
        of(21, Scope::Product(11), "0"),
        of(22, Scope::Category(4), "0"),
        of(23, Scope::Variant(11), "20.01"),
    ];
    assert_eq!(winner(&others), None);
    assert_eq!(winner(std::slice::from_ref(&everything)), Some(9));
    assert_eq!(winner(&[everything.clone(), top.clone()]), Some(8));
    assert_eq!(winner(&[top.clone(), own.clone()]), Some(1));
    assert_eq!(winner(&[own.clone(), product.clone()]), Some(2));
    assert_eq!(winner(&[product, variant, everything]), Some(3));

    // The larger quantity counts before the deeper category, and the newer rule last.
    let top_from_ten = of(7, Scope::Category(1), "10");
    assert_eq!(winner(&[own, top_from_ten]), Some(7));
    assert_eq!(winner(&[top, of(4, Scope::Category(1), "0")]), Some(8));
}

#[test]
fn both_ends_of_the_period_count() {
    let during = |start: Option<&str>, end: Option<&str>| {
        let rule = Rule {
            start: start.map(date),
            end: end.map(date),
            ..rule(1, Scope::All, Formula::Fixed(Dec::ONE))
        };
        winner(&[rule]).is_some()
    };
    assert!(during(Some("2026-06-15"), Some("2026-06-15")));
    assert!(!during(Some("2026-06-16"), None));
    assert!(!during(None, Some("2026-06-14")));
}

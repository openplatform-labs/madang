//! Checks random documents, prices and costs against results that data/make_cases.py worked out with exact fractions.

mod cases;

use mbase::{Date, Dec, Json};
use mcalc::cost::{Stock, issue, receive};
use mcalc::price::{Adjustment, Base, Formula, Item, Order, Pricelist, Rule, Scope, price};
use mcalc::tax::{LineAmounts, compute, split};
use mcalc::unit::Unit;

/// As the cases show it: `[untaxed, [[tax, base, amount], ..]]`.
fn shown(amounts: &LineAmounts) -> Json {
    let share = |share: &mcalc::tax::TaxShare| {
        let values = vec![
            Json::from(share.tax),
            Json::from(share.base),
            Json::from(share.amount),
        ];
        Json::from(values)
    };
    let shares: Vec<Json> = amounts.taxes.iter().map(share).collect();
    Json::from(vec![Json::from(amounts.untaxed), Json::from(shares)])
}

#[cfg(test)]
fn check_taxes(case: &Json) {
    let (lines, rounding, step) = cases::document(case);
    let document = compute(&lines, rounding, step).unwrap();
    let result: Vec<Json> = document.lines.iter().map(shown).collect();
    assert_eq!(result, case.arr("result").unwrap(), "{case}");
    assert_eq!(document.untaxed, case.dec("untaxed").unwrap(), "{case}");
    assert_eq!(document.tax, case.dec("tax").unwrap(), "{case}");
    assert_eq!(document.total, case.dec("total").unwrap(), "{case}");

    if case.get("part").is_some() {
        let part = case.dec("part").unwrap();
        let parts = split(&lines, &document, part, step).unwrap();
        let result: Vec<Json> = parts.iter().map(|part| shown(&part.amounts)).collect();
        assert_eq!(result, case.arr("split").unwrap(), "{case}");
    }
}

#[cfg(test)]
fn unit(id: i64) -> Unit {
    let (size, per) = match id {
        1 => (1, 1),
        2 => (12, 1),
        3 => (1, 7),
        _ => panic!("no unit {id}"),
    };
    Unit {
        id,
        root: 1,
        size: Dec::from(size),
        per: Dec::from(per),
    }
}

/// A day of June 2026, or no limit for 0.
#[cfg(test)]
fn day(json: &Json, key: &str) -> Option<Date> {
    match u32::try_from(json.int(key).unwrap()).unwrap() {
        0 => None,
        day => Some(Date::from_ymd(2026, 6, day).unwrap()),
    }
}

#[cfg(test)]
fn formula(json: &Json) -> Formula {
    if let Some(fixed) = json.get("fixed") {
        return Formula::Fixed(fixed.as_dec().unwrap());
    }
    let base = match json.get("base").unwrap() {
        Json::Int(id) => Base::Pricelist(*id),
        Json::Str(name) if name == "cost" => Base::Cost,
        _ => Base::ListPrice,
    };
    let round = json.dec("round").unwrap();
    Formula::Adjusted(Adjustment {
        base,
        discount: json.dec("discount").unwrap(),
        round: round.is_positive().then_some(round),
        surcharge: json.dec("surcharge").unwrap(),
        min_margin: json.get("low").and_then(Json::as_dec),
        max_margin: json.get("high").and_then(Json::as_dec),
    })
}

#[cfg(test)]
fn rule(json: &Json) -> Rule {
    let of = json.int("of").unwrap();
    let scope = match json.str("scope").unwrap() {
        "variant" => Scope::Variant(of),
        "product" => Scope::Product(of),
        "category" => Scope::Category(of),
        _ => Scope::All,
    };
    let unit = json.int("unit").unwrap();
    Rule {
        id: json.int("id").unwrap(),
        scope,
        unit: (unit != 0).then_some(unit),
        min_quantity: json.dec("min").unwrap(),
        start: day(json, "start"),
        end: day(json, "end"),
        formula: formula(json),
    }
}

#[cfg(test)]
fn pricelist(json: &Json) -> Pricelist {
    let [id, rate, rules] = json.as_arr().unwrap() else {
        panic!("not a list: {json}")
    };
    Pricelist {
        id: id.as_int().unwrap(),
        rate: rate.as_dec().unwrap(),
        rules: rules.as_arr().unwrap().iter().map(rule).collect(),
    }
}

#[cfg(test)]
fn check_price(case: &Json) {
    let lists = case.arr("lists").unwrap().iter();
    let lists: Vec<Pricelist> = lists.map(pricelist).collect();
    let json = case.get("item").unwrap();
    let item = Item {
        variant: 11,
        product: 10,
        categories: vec![3, 2, 1],
        unit: unit(json.int("unit").unwrap()),
        list_price: json.dec("list").unwrap(),
        extra: json.dec("extra").unwrap(),
        cost: json.dec("cost").unwrap(),
    };
    let json = case.get("order").unwrap();
    let order = Order {
        quantity: json.dec("quantity").unwrap(),
        unit: unit(json.int("unit").unwrap()),
        date: Date::from_ymd(2026, 6, 15).unwrap(),
    };
    let found = price(&lists, 3, &item, &order).unwrap();
    assert_eq!(
        found.rule,
        case.get("rule").and_then(Json::as_int),
        "{case}"
    );
    assert_eq!(found.price, case.dec("price").unwrap(), "{case}");
    assert_eq!(found.full_price, case.dec("full").unwrap(), "{case}");
    assert_eq!(found.discount, case.dec("percent").unwrap(), "{case}");
}

#[cfg(test)]
fn check_cost(case: &Json) {
    let step = case.dec("step").unwrap();
    let mut stock = Stock {
        quantity: Dec::ZERO,
        value: Dec::ZERO,
        cost: case.dec("cost").unwrap(),
    };
    for step_json in case.arr("moves").unwrap() {
        let words = step_json.as_arr().unwrap();
        let number = |index: usize| words[index].as_dec().unwrap();
        if words[0].as_str() == Some("in") {
            let received = receive(&stock, number(1), number(2), step).unwrap();
            assert_eq!(received.correction, number(3), "{case}");
            stock = received.stock;
        } else {
            let issued = issue(&stock, number(1), step).unwrap();
            assert_eq!(issued.value, number(2), "{case}");
            stock = issued.stock;
        }
        let after = [stock.quantity, stock.value, stock.cost].map(Json::from);
        assert_eq!(words.last().unwrap(), &Json::from(after.to_vec()), "{case}");
    }
}

#[test]
fn agrees_with_exact_arithmetic() {
    let cases = cases::read();
    for case in &cases {
        match case.str("kind").unwrap() {
            "tax" => check_taxes(case),
            "price" => check_price(case),
            "cost" => check_cost(case),
            kind => panic!("no kind {kind}"),
        }
    }
    assert!(cases.len() >= 290, "only {} cases", cases.len());
    println!("{} cases", cases.len());
}

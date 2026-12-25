//! The cases that data/make_cases.py wrote. `MCALC_CASES=file` reads others, such as a much longer file.

use mbase::{Dec, Json};
use mcalc::tax::{Line, Rounding, Tax, TaxAmount};
use std::env;
use std::fs;

#[cfg(test)]
pub fn read() -> Vec<Json> {
    let text = match env::var("MCALC_CASES") {
        Ok(path) => fs::read_to_string(path).unwrap(),
        Err(_) => include_str!("../data/oracle.jsonl").to_string(),
    };
    let lines = text.lines();
    lines.map(|line| Json::parse(line).unwrap()).collect()
}

/// What a case of the kind "tax" gives to `compute`.
#[cfg(test)]
pub fn document(case: &Json) -> (Vec<Line>, Rounding, Dec) {
    let pool: Vec<Tax> = case.arr("pool").unwrap().iter().map(tax).collect();
    let lines = case.arr("lines").unwrap().iter();
    let lines = lines.map(|json| line(json, &pool)).collect();
    let rounding = if case.bool("by_line").unwrap() {
        Rounding::PerLine
    } else {
        Rounding::PerDocument
    };
    (lines, rounding, case.dec("step").unwrap())
}

#[cfg(test)]
fn tax(json: &Json) -> Tax {
    let flag = |key: &str| json.get(key).and_then(Json::as_bool).unwrap_or(false);
    let amount = match json.get("members") {
        Some(members) => TaxAmount::Group(members.as_arr().unwrap().iter().map(tax).collect()),
        None => {
            let rate = json.dec("rate").unwrap();
            match json.str("kind").unwrap() {
                "percent" => TaxAmount::Percent(rate),
                "division" => TaxAmount::Division(rate),
                "fixed" => TaxAmount::Fixed(rate),
                kind => panic!("no kind {kind}"),
            }
        }
    };
    Tax {
        id: json.int("id").unwrap(),
        sequence: json.int("sequence").unwrap(),
        amount,
        price_included: flag("included"),
        affects_next: flag("affects"),
        affected: flag("affected"),
    }
}

#[cfg(test)]
fn line(json: &Json, pool: &[Tax]) -> Line {
    let [unit_price, quantity, discount, ids] = json.as_arr().unwrap() else {
        panic!("not a line: {json}")
    };
    let ids = ids.as_arr().unwrap().iter().map(|id| id.as_int().unwrap());
    let find = |id: i64| pool.iter().find(|tax| tax.id == id).unwrap().clone();
    Line {
        unit_price: unit_price.as_dec().unwrap(),
        quantity: quantity.as_dec().unwrap(),
        discount: discount.as_dec().unwrap(),
        taxes: ids.map(find).collect(),
    }
}

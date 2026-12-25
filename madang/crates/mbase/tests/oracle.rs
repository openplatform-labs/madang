//! Checks `Dec` and `Date` against results that data/make_cases.py worked out with exact fractions.
//! `MBASE_CASES=file` checks another file of cases, such as a much longer one.

use mbase::{Date, Dec, Error, Res, Round};
use std::env;
use std::fs;

#[cfg(test)]
fn dec(text: &str) -> Dec {
    Dec::parse(text).unwrap()
}

#[cfg(test)]
fn show(result: Res<String>) -> String {
    match result {
        Ok(text) => text,
        Err(Error::Overflow) => "overflow".to_string(),
        Err(Error::Invalid(_)) => "invalid".to_string(),
        Err(other) => panic!("{other}"),
    }
}

fn shown(result: Res<Dec>) -> String {
    show(result.map(|value| value.to_string()))
}

#[cfg(test)]
fn mode(name: &str) -> Round {
    match name {
        "HalfUp" => Round::HalfUp,
        "HalfEven" => Round::HalfEven,
        "HalfDown" => Round::HalfDown,
        "Up" => Round::Up,
        "Down" => Round::Down,
        _ => panic!("no mode {name}"),
    }
}

#[cfg(test)]
fn answer(case: &[&str]) -> String {
    match case {
        ["add", a, b] => shown(dec(a).add(dec(b))),
        ["sub", a, b] => shown(dec(a).sub(dec(b))),
        ["mul", a, b] => shown(dec(a).mul(dec(b))),
        ["div", a, b] => shown(dec(a).div(dec(b))),
        ["mul_div", a, b, c] => shown(dec(a).mul_div(dec(b), dec(c))),
        ["step", name, a, step] => shown(dec(a).round_step(dec(step), mode(name))),
        ["digits", digits, a] => shown(dec(a).round_digits(digits.parse().unwrap())),
        ["fixed", digits, a] => dec(a).fixed(digits.parse().unwrap()),
        ["grouped", digits, a] => dec(a).grouped(digits.parse().unwrap()),
        ["months", start, months] => {
            let moved = Date::parse(start)
                .unwrap()
                .add_months(months.parse().unwrap());
            show(moved.map(|date| date.to_string()))
        }
        ["day", day, days] => {
            let date = Date::parse(day).unwrap();
            assert_eq!(date.days().to_string(), *days, "{day}");
            assert_eq!(Date::from_days(date.days()).unwrap().to_string(), *day);
            date.weekday().to_string()
        }
        _ => panic!("no such case: {case:?}"),
    }
}

#[test]
fn agrees_with_exact_arithmetic() {
    let cases = match env::var("MBASE_CASES") {
        Ok(path) => fs::read_to_string(path).unwrap(),
        Err(_) => include_str!("data/oracle.txt").to_string(),
    };
    let mut count = 0;
    for line in cases.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        let (expected, case) = words.split_last().unwrap();
        assert_eq!(answer(case), *expected, "{line}");
        count += 1;
    }
    assert!(count >= 3000, "only {count} cases");
    println!("{count} cases");
}

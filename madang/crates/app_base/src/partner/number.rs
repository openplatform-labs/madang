//! The Korean business registration number: `123-45-67891`, where the last digit checks the others.

use super::{MODEL, follow, must_follow};
use crate::country::KOREA;
use crate::refuse;
use mbase::Res;
use mkernel::*;

const LENGTH: usize = 10;
const WEIGHTS: [u32; 9] = [1, 3, 7, 1, 3, 7, 1, 3, 5];
const WRONG: &str = "'사업자등록번호'가 맞지 않습니다. 열 자리 숫자를 확인해 주십시오.";

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.extend(MODEL)
        .field(
            "business_number",
            text("사업자등록번호")
                .indexed()
                .compute(follow_number, &["parent_id.business_number"])
                .stored()
                .editable()
                .recursive()
                .no_copy()
                .tracked()
                .help("외국 거래처는 그 나라의 세금 번호를 적습니다."),
        )
        .field(
            "number_digits",
            text("번호 숫자")
                .compute(digits_only, &["business_number"])
                .stored(),
        )
        .field(
            "has_same_number",
            boolean("같은 번호 있음")
                .compute(has_same_number, &["business_number", "commercial_id"]),
        )
        .constraint(
            &["business_number", "country_id", "parent_id"],
            check_number,
        )
        .on_create(tidy)
        .on_change(&["business_number"], tidy)
        .onchange(&["business_number"], tidy_draft)
        .done()
}

/// Ten digits as they are written, whatever stands between them. `None` if the digits are not ten or the last one is
/// wrong.
pub fn parse(text: &str) -> Option<String> {
    let mut digits = Vec::new();
    for letter in text.trim().chars() {
        match letter.to_digit(10) {
            Some(digit) => digits.push(digit),
            None if letter == '-' || letter == ' ' => {}
            None => return None,
        }
    }
    let (last, first) = digits.split_last()?;
    let is_blank = digits.iter().all(|digit| *digit == 0);
    if digits.len() != LENGTH || is_blank || check_digit(first)? != *last {
        return None;
    }
    let mut text = String::new();
    for (place, digit) in digits.iter().enumerate() {
        if place == 3 || place == 5 {
            text.push('-');
        }
        text.push(char::from_digit(*digit, 10)?);
    }
    Some(text)
}

/// The tenth digit for the first nine.
pub fn check_digit(first: &[u32]) -> Option<u32> {
    if first.len() != WEIGHTS.len() {
        return None;
    }
    let mut sum: u32 = 0;
    for (digit, weight) in first.iter().zip(WEIGHTS) {
        sum = sum.checked_add(digit.checked_mul(weight)?)?;
    }
    // The tens of the last product count as well.
    let tens = first.last()?.checked_mul(5)?.checked_div(10)?;
    let rest = sum.checked_add(tens)?.checked_rem(10)?;
    10u32.checked_sub(rest)?.checked_rem(10)
}

fn follow_number(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    follow(tx, ids, &["business_number"])
}

fn digits_only(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut digits = tx.text(MODEL, *id, "business_number")?;
        digits.retain(|letter| letter.is_ascii_digit());
        tx.assign(MODEL, *id, "number_digits", digits)?;
    }
    Ok(())
}

/// Several records may have one number, such as two departments that are billed apart. It is only pointed out, also for
/// one that was archived, which is better restored than made again.
fn has_same_number(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let number = tx.text(MODEL, *id, "business_number")?;
        let own = tx.link(MODEL, *id, "commercial_id")?;
        let others = field("business_number")
            .eq(number.as_str())
            .and(field("parent_id").is_empty())
            .and(field("id").ne(own));
        let others = Query::new(others).archived().page(0, 1);
        let found = !number.is_empty() && !tx.page(MODEL, &others)?.is_empty();
        tx.assign(MODEL, *id, "has_same_number", found)?;
    }
    Ok(())
}

/// Without a country only a number of ten digits is taken for a Korean one.
fn is_korean(tx: &mut Tx, id: i64, number: &str) -> Res<bool> {
    let country = tx.text(MODEL, id, "country_id.code")?;
    if !country.is_empty() {
        return Ok(country == KOREA);
    }
    let digits = number.chars().filter(|letter| letter.is_ascii_digit());
    let is_plain = |letter: char| letter.is_ascii_digit() || letter == '-' || letter == ' ';
    Ok(digits.count() == LENGTH && number.chars().all(is_plain))
}

fn check_number(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    must_follow(tx, ids, "business_number")?;
    for id in ids {
        let number = tx.text(MODEL, *id, "business_number")?;
        let is_top = tx.link(MODEL, *id, "parent_id")?.is_none();
        if is_top && !number.is_empty() && is_korean(tx, *id, &number)? && parse(&number).is_none()
        {
            return Err(refuse(WRONG));
        }
    }
    Ok(())
}

fn tidy(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let number = tx.text(MODEL, *id, "business_number")?;
        let is_top = tx.link(MODEL, *id, "parent_id")?.is_none();
        if number.is_empty() || !is_top {
            continue;
        }
        let tidied = match is_korean(tx, *id, &number)? {
            true => parse(&number),
            false => Some(number.trim().to_uppercase()),
        };
        if let Some(tidied) = tidied.filter(|tidied| *tidied != number) {
            tx.set(MODEL, *id, "business_number", tidied)?;
        }
    }
    Ok(())
}

fn tidy_draft(tx: &mut Tx, id: i64) -> Res<()> {
    let number = tx.text(MODEL, id, "business_number")?;
    if !number.is_empty() && is_korean(tx, id, &number)? && parse(&number).is_none() {
        tx.notice(WRONG);
        return Ok(());
    }
    tidy(tx, &[id])
}

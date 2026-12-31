//! For a bill that was begun without an order: takes what was ordered from this vendor onto it.

use super::create::{is_on, item, part};
use crate::line::{self, exact};
use crate::{gap, must, refuse};
use app_account::entry::{self, LINE};
use app_base::{product, unit};
use mbase::{Dec, Res, Round};
use mkernel::*;

/// The lines of confirmed orders that the vendor could bill, with what it may bill now.
pub(crate) fn rows(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Vals> {
    let mut rows = Vec::new();
    if let [bill] = ids {
        for line in open_lines(tx, *bill)? {
            let order = tx.text(line::MODEL, line, "order_id.name")?;
            let name = line::what(tx, line)?;
            let unit = tx.link_label(line::MODEL, line, "unit_id")?;
            if line::is_by_amount(tx, line)? {
                rows.push(Cmd::Create(vals! {
                    "id" => line,
                    "line" => format!("{order} · {name}"),
                    "amount" => tx.dec(line::MODEL, line, "open_amount")?,
                }));
                continue;
            }
            let owed = tx.dec(line::MODEL, line, "to_bill")?;
            let coming = tx.dec(line::MODEL, line, "to_receive")?;
            let coming = if coming.is_zero() {
                String::new()
            } else {
                format!(", 받을 것 {}", coming.shown())
            };
            rows.push(Cmd::Create(vals! {
                "id" => line,
                "line" => format!("{order} · {name} ({unit}{coming})"),
                "quantity" => owed.round_digits(4)?,
            }));
        }
    }
    if rows.is_empty() {
        return Err(refuse("이 공급처에는 청구받을 발주가 없습니다."));
    }
    Ok(vals! { "lines" => rows })
}

/// What was typed, or nothing.
pub(super) fn typed(row: &Vals, name: &str) -> Res<Dec> {
    if row.value(name).is_empty() {
        return Ok(Dec::ZERO);
    }
    row.dec(name)
}

fn open_lines(tx: &mut Tx, bill: i64) -> Res<Vec<i64>> {
    let open = field("to_bill")
        .ne(0)
        .or(field("to_receive").gt(0))
        .or(field("open_amount").ne(0));
    let own = field("state")
        .eq("confirmed")
        .and(field("kind").eq("item"))
        .and(field("partner_id").eq(tx.link(entry::MODEL, bill, "commercial_id")?))
        .and(field("currency_id").eq(tx.link(entry::MODEL, bill, "currency_id")?))
        .and(field("company_id").eq(tx.link(entry::MODEL, bill, "company_id")?))
        .and(open);
    let mut found = Vec::new();
    for line in tx.sudo(|tx| tx.search(line::MODEL, own))? {
        if !is_on(tx, bill, line)? {
            found.push(line);
        }
    }
    Ok(found)
}

pub(super) fn run(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let [bill] = ids else {
        return Err(refuse("한 장씩 가져오십시오."));
    };
    if !tx.may_record(entry::MODEL, *bill, Access::Read)? {
        return Err(refuse("볼 수 없는 청구서입니다."));
    }
    let known = open_lines(tx, *bill)?;
    let mut place = 0;
    for item in tx.links(entry::MODEL, *bill, "item_ids")? {
        place = place.max(tx.int(LINE, item, "sequence")?);
    }
    let mut origins: Vec<String> = Vec::new();
    let mut made = Vec::new();
    for row in args.rows("lines") {
        let line = row.int("id")?;
        let (quantity, amount) = (typed(&row, "quantity")?, typed(&row, "amount")?);
        if quantity.is_zero() && amount.is_zero() {
            continue;
        }
        if !known.contains(&line) {
            return Err(refuse(
                "그 사이에 바뀐 품목이 있습니다. 창을 닫고 다시 열어 주십시오.",
            ));
        }
        let by_amount = line::is_by_amount(tx, line)?;
        if by_amount != quantity.is_zero() || by_amount == amount.is_zero() {
            return Err(refuse(
                "금액으로 청구받는 품목에는 '청구 금액'만, 다른 품목에는 '청구 수량'만 적으십시오.",
            ));
        }
        place = place.saturating_add(10);
        origins.push(tx.text(line::MODEL, line, "order_id.name")?);
        if by_amount {
            made.push(
                part(tx, line, amount)?
                    .set("item_of", *bill)
                    .set("sequence", place),
            );
            continue;
        }
        let product = must(tx.link(line::MODEL, line, "product_id")?, "상품")?;
        let own = must(tx.link(product::MODEL, product, "unit_id")?, "단위")?;
        let unit = must(tx.link(line::MODEL, line, "unit_id")?, "단위")?;
        let quantity = exact(tx, quantity, unit, own)?;
        let quantity = quantity.round_step(unit::step(tx, own)?, Round::HalfUp)?;
        made.push(
            item(tx, line, quantity)?
                .set("item_of", *bill)
                .set("sequence", place),
        );
    }
    if made.is_empty() {
        return Err(refuse("청구서에 넣을 수량이나 금액을 적으십시오."));
    }
    let made = tx.create_many(LINE, made)?;
    gap::settle_accounts(tx, &made)?;
    let origin = tx.text(entry::MODEL, *bill, "origin")?;
    if origin.is_empty() {
        origins.dedup();
        tx.set(entry::MODEL, *bill, "origin", origins.join(", "))?;
    }
    Ok(Outcome::Done)
}

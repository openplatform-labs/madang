//! Everything that has to be true of the whole company after whatever somebody did.

use crate::firm::*;
use app_stock::value;
use mbase::{Date, Dec, Error, Res};
use mkernel::*;
use mui::{Report, ReportCell, Views};
use std::collections::BTreeMap;

/// The rules between the modules, without the reports. If somebody has changed invoices by hand, they may be off what
/// their orders are worth.
pub fn hold(tx: &mut Tx, is_rough: bool) -> Res<()> {
    app_stock::check::invariants(tx)?;
    match app_sale::check::invariants(tx) {
        Err(Error::Bug(words)) if is_rough && words.contains("its invoices are") => {}
        other => other?,
    }
    entries_balance(tx)?;
    numbers_have_no_gap(tx)?;
    payments_follow_entries(tx)?;
    open_amounts_are_what_is_not_matched(tx)?;
    stock_is_in_the_books(tx)?;
    clearing_is_what_is_open(tx)
}

fn sum(tx: &mut Tx, model: &str, domain: Domain, name: &str) -> Res<Dec> {
    let found = tx.group(model, domain, &[], &[name])?;
    let sum = found.first().and_then(|group| group.sums.first().copied());
    Ok(sum.unwrap_or(Dec::ZERO))
}

fn posted() -> Domain {
    field("state").eq("posted")
}

fn entries_balance(tx: &mut Tx) -> Res<()> {
    for group in tx.group(LINE, posted(), &["move_id"], &["balance"])? {
        if group.sums.first().is_some_and(|sum| !sum.is_zero()) {
            return wrong(format!("entry {:?} doesn't balance", group.keys));
        }
    }
    Ok(())
}

/// Every series goes from 1 on without a gap, and a number is there once.
fn numbers_have_no_gap(tx: &mut Tx) -> Res<()> {
    let mut found: BTreeMap<(i64, String), Vec<i64>> = BTreeMap::new();
    for id in tx.search(ENTRY, field("name").is_set())? {
        let company = tx.link(ENTRY, id, "company_id")?.unwrap_or(0);
        let series = tx.text(ENTRY, id, "series")?;
        let number = tx.int(ENTRY, id, "number")?;
        found.entry((company, series)).or_default().push(number);
    }
    for ((_, series), mut numbers) in found {
        numbers.sort_unstable();
        for (place, number) in (1i64..).zip(&numbers) {
            if place != *number {
                return wrong(format!("{series}{number} stands at place {place}"));
            }
        }
    }
    if tx.count(ENTRY, posted().and(field("name").is_empty()))? > 0 {
        return wrong("a posted entry has no number".to_string());
    }
    Ok(())
}

fn payments_follow_entries(tx: &mut Tx) -> Res<()> {
    for id in tx.search(PAYMENT, Domain::All)? {
        let state = tx.text(PAYMENT, id, "state")?;
        let Some(entry) = tx.link(PAYMENT, id, "move_id")? else {
            if state == "posted" {
                return wrong(format!("payment {id} has no entry"));
            }
            continue;
        };
        let booked = tx.text(ENTRY, entry, "state")?;
        // A payment that was taken back keeps its entry, and another entry stands against it.
        let is_back = state == "reversed"
            && booked == "posted"
            && tx.count(ENTRY, posted().and(field("reversed_id").eq(entry)))? == 1;
        if booked != state && !is_back {
            return wrong(format!("payment {id} is {state}, its entry {booked}"));
        }
    }
    Ok(())
}

/// Seen from the matches alone.
fn open_amounts_are_what_is_not_matched(tx: &mut Tx) -> Res<()> {
    let mut matched: BTreeMap<i64, [Dec; 2]> = BTreeMap::new();
    for id in tx.search(MATCH, Domain::All)? {
        for (side, is_debit) in [("debit_line_id", true), ("credit_line_id", false)] {
            let line = tx.link(MATCH, id, side)?.unwrap_or(0);
            let sums = matched.entry(line).or_default();
            for (sum, name) in sums.iter_mut().zip(["amount", "amount_currency"]) {
                let amount = tx.dec(MATCH, id, name)?;
                *sum = if is_debit {
                    sum.add(amount)?
                } else {
                    sum.sub(amount)?
                };
            }
        }
    }
    let kept = field("account_id.can_match").eq(true);
    for line in tx.search(LINE, posted().and(kept))? {
        let sums = matched.remove(&line).unwrap_or_default();
        let sides = [
            ("balance", "residual"),
            ("amount_currency", "residual_currency"),
        ];
        for (place, (whole, open)) in sides.iter().enumerate() {
            let whole = tx.dec(LINE, line, whole)?;
            let open = tx.dec(LINE, line, open)?;
            let is_past_zero = !open.is_zero() && open.is_negative() != whole.is_negative();
            if open != whole.sub(sums[place])? || is_past_zero {
                return wrong(format!("{open} of {whole} is open on line {line}"));
            }
        }
        let is_exchange = tx.flag(LINE, line, "move_id.is_exchange")?;
        let foreign = tx.dec(LINE, line, "amount_currency")?;
        if !is_exchange
            && !foreign.is_zero()
            && tx.dec(LINE, line, "residual_currency")?.is_zero()
            && !tx.dec(LINE, line, "residual")?.is_zero()
        {
            return wrong(format!("line {line} is paid, but something is left of it"));
        }
    }
    if let Some((line, sums)) = matched.first_key_value() {
        return wrong(format!(
            "{sums:?} is matched on line {line}, which isn't posted"
        ));
    }
    Ok(())
}

/// For every product and for all of them.
fn stock_is_in_the_books(tx: &mut Tx) -> Res<()> {
    let mut worth = Dec::ZERO;
    let keys = ["company_id", "product_id"];
    for group in tx.group(value::MODEL, Domain::All, &keys, &["total"])? {
        let ids: Vec<i64> = group
            .keys
            .iter()
            .filter_map(|key| key.as_ref_id())
            .collect();
        let total = group.sums.first().copied().unwrap_or(Dec::ZERO);
        let mut booked = Dec::ZERO;
        for amount in app_valuation::balances(tx, ids[1], ids[0])?.values() {
            booked = booked.add(*amount)?;
        }
        if booked != total {
            return wrong(format!("product {ids:?} is worth {total}, booked {booked}"));
        }
        worth = worth.add(total)?;
    }
    let own = posted().and(field("account_id.type").eq("inventory"));
    let booked = sum(tx, LINE, own, "balance")?;
    if booked != worth {
        return wrong(format!("the stock is worth {worth}, booked {booked}"));
    }
    Ok(())
}

/// What is on the clearing account comes from lines of orders of which more has come than is billed, or the other way
/// round, and from bills without an order.
fn clearing_is_what_is_open(tx: &mut Tx) -> Res<()> {
    let mut explained = Dec::ZERO;
    for line in tx.search(BOUGHT, field("kind").eq("item"))? {
        let billed = field("purchase_line_id")
            .eq(line)
            .and(field("clears_receipt").eq(true));
        let billed = sum(tx, LINE, posted().and(billed), "balance")?;
        let settled = posted().and(field("gap_line_id").eq(line));
        let settled = sum(tx, LINE, settled, "balance")?;
        let came = field("move_id.purchase_line_id").eq(line);
        let came = sum(tx, value::MODEL, came, "amount")?;
        let left = billed.add(settled)?.sub(came)?;
        explained = explained.add(left)?;

        let received = tx.dec(BOUGHT, line, "received")?;
        let mut invoiced = Dec::ZERO;
        for item in tx.links(BOUGHT, line, "bill_item_ids")? {
            if tx.text(LINE, item, "state")? == "posted" {
                let quantity = tx.dec(LINE, item, "quantity")?;
                let from = tx.link(LINE, item, "unit_id")?.unwrap_or(0);
                let to = tx.link(BOUGHT, line, "product_id.unit_id")?.unwrap_or(0);
                let quantity =
                    app_base::unit::convert(tx, quantity, from, to, mbase::Round::HalfUp)?;
                invoiced = if tx.text(LINE, item, "move_kind")? == "purchase_refund" {
                    invoiced.sub(quantity)?
                } else {
                    invoiced.add(quantity)?
                };
            }
        }
        let from = tx.link(BOUGHT, line, "unit_id")?.unwrap_or(0);
        let to = tx.link(BOUGHT, line, "product_id.unit_id")?.unwrap_or(0);
        let received = app_base::unit::convert(tx, received, from, to, mbase::Round::HalfUp)?;
        let is_goods = tx.text(BOUGHT, line, "product_id.type")? == "goods";
        if is_goods && received == invoiced && !left.is_zero() {
            let name = tx.label(BOUGHT, line)?;
            return wrong(format!("{name} came and is billed, but {left} is left"));
        }
    }
    // Bought without an order, and what is sent back to a vendor that no order names.
    let alone = field("purchase_line_id")
        .is_empty()
        .and(field("clears_receipt").eq(true));
    explained = explained.add(sum(tx, LINE, posted().and(alone), "balance")?)?;
    let alone = field("move_id.purchase_line_id")
        .is_empty()
        .and(field("kind").eq("supplier"));
    explained = explained.sub(sum(tx, value::MODEL, alone, "amount")?)?;
    let account = balance(tx, "2090")?;
    if account != explained {
        return wrong(format!(
            "{account} waits for bills, {explained} is explained"
        ));
    }
    Ok(())
}

/// The amount in a cell, zero for an empty one.
fn amount(cell: &ReportCell) -> Dec {
    match cell {
        ReportCell::Money(amount, _) | ReportCell::Number(amount) => *amount,
        _ => Dec::ZERO,
    }
}

pub fn total(report: &Report, column: usize) -> Dec {
    report.totals.get(column).map_or(Dec::ZERO, amount)
}

/// The amount in this column of the row whose first cell says so.
pub fn cell(report: &Report, name: &str, column: usize) -> Dec {
    let found = report.rows.iter().find(
        |row| matches!(row.cells.first(), Some(ReportCell::Text(label)) if label.trim() == name),
    );
    found
        .and_then(|row| row.cells.get(column))
        .map_or(Dec::ZERO, amount)
}

/// What the reports say of the books at the end of a day.
pub fn reports_agree(tx: &mut Tx, views: &Views, on: Date) -> Res<()> {
    let run = |tx: &mut Tx, key: &str, params: Vals| (views.report(key)?.run)(tx, &params);
    let same = |name: &str, first: Dec, second: Dec| {
        if first == second {
            return Ok(());
        }
        wrong(format!("{name} on {on}: {first} and {second}"))
    };
    let trial = run(tx, "account.trial", vals! { "until" => on })?;
    same("sums", total(&trial, 2), total(&trial, 3))?;
    same("balances", total(&trial, 1), total(&trial, 4))?;

    let sheet = run(tx, "account.balance", vals! { "on" => on })?;
    let assets = cell(&sheet, "자산 총계", 1);
    same("the sheet", assets, cell(&sheet, "부채와 자본 총계", 1))?;

    for (kind, sign) in [("receivable", Dec::ONE), ("payable", Dec::from_int(-1)?)] {
        let own = posted()
            .and(field("account_type").eq(kind))
            .and(field("date").le(on));
        let booked = sum(tx, LINE, own, "balance")?.mul(sign)?;
        let aged = run(tx, &format!("account.{kind}"), vals! { "on" => on })?;
        same(kind, total(&aged, 7), booked)?;
    }

    let start = Date::from_ymd(on.year(), 1, 1)?;
    let vat = run(tx, "account.vat", vals! { "since" => start, "until" => on })?;
    let own = posted()
        .and(field("account_id.code").is_in(["2050", "1160"]))
        .and(field("tax_id").is_set())
        .and(field("date").ge(start))
        .and(field("date").le(on));
    let owed = sum(tx, LINE, own, "balance")?.neg()?;
    let words = if owed.is_negative() {
        "돌려받을 세액"
    } else {
        "낼 세액"
    };
    same("the tax", cell(&vat, words, 4), owed.abs()?)?;

    let today = tx.today();
    let inventory = posted().and(field("account_id.type").eq("inventory"));
    let inventory = sum(tx, LINE, inventory, "balance")?;
    same("the stock", value::value_at(tx, today)?, inventory)
}

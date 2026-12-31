//! Matching an invoice with payments and refunds that are already there, and undoing it.

use super::{MODEL, pair, undo as undo_matches};
use crate::entry::{LINE, MODEL as MOVE, held};
use crate::refuse;
use mbase::{Dec, Error, Res};
use mcalc::money;
use mkernel::*;

/// The lines that could settle this document, the oldest first.
pub(crate) fn candidates(tx: &mut Tx, document: i64) -> Res<Vec<i64>> {
    let Some(due) = open_dues(tx, document)?.first().copied() else {
        return Ok(Vec::new());
    };
    let is_debit = tx.dec(LINE, due, "residual_currency")?.is_positive();
    let other = if is_debit {
        field("residual_currency").lt(0)
    } else {
        field("residual_currency").gt(0)
    };
    let wanted = field("is_open")
        .eq(true)
        .and(field("state").eq("posted"))
        .and(field("company_id").eq(tx.link(LINE, due, "company_id")?))
        .and(field("account_id").eq(tx.link(LINE, due, "account_id")?))
        .and(field("partner_id").eq(tx.link(LINE, due, "partner_id")?))
        .and(field("currency_id").eq(tx.link(LINE, due, "currency_id")?))
        .and(field("move_id").ne(document))
        .and(other);
    tx.page(LINE, &Query::new(wanted).order("date, id"))
}

fn open_dues(tx: &mut Tx, document: i64) -> Res<Vec<i64>> {
    let open = field("move_id")
        .eq(document)
        .and(field("kind").eq("due"))
        .and(field("is_open").eq(true));
    let mut found = Vec::new();
    for line in tx.page(LINE, &Query::new(open).order("id"))? {
        let day = held::day(tx, line)?;
        found.push((day.is_none(), day, line));
    }
    found.sort_unstable();
    Ok(found.into_iter().map(|(_, _, line)| line).collect())
}

/// One row for each candidate, with as much of it as the document needs.
pub(crate) fn start(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Vals> {
    let [document] = ids else {
        return Ok(Vals::new());
    };
    tx.sudo(|tx| {
        let mut rest = tx.dec(MOVE, *document, "residual")?;
        let mut rows = Vec::new();
        for line in candidates(tx, *document)? {
            let open = tx.dec(LINE, line, "residual_currency")?.abs()?;
            let amount = open.min(rest);
            rest = rest.sub(amount)?;
            let row = vals! {
                "id" => line,
                "document" => describe(tx, line, open)?,
                "amount" => amount,
            };
            rows.push(Cmd::Create(row));
        }
        if rows.is_empty() {
            return Err(refuse("이 거래처와는 맞출 내역이 없습니다."));
        }
        Ok(vals! { "rows" => rows })
    })
}

fn describe(tx: &mut Tx, line: i64, open: Dec) -> Res<String> {
    let number = tx.text(LINE, line, "number")?;
    let date = tx.date(LINE, line, "date")?;
    let date = date.map_or(String::new(), |date| date.to_string());
    let currency = tx.link(LINE, line, "currency_id")?.unwrap_or(0);
    let step = app_base::currency::step(tx, currency)?;
    let open = open.grouped(money::digits(step));
    Ok(format!("{number} ({date}, 남은 금액 {open})"))
}

pub(crate) fn run(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let [document] = ids else {
        return Err(refuse("한 건씩 맞추어 주십시오."));
    };
    let allowed = candidates(tx, *document)?;
    let mut count = 0usize;
    for row in args.rows("rows") {
        let line = row.int("id")?;
        let amount = row.dec("amount").unwrap_or(Dec::ZERO);
        if amount.is_zero() {
            continue;
        }
        if !allowed.contains(&line) {
            return Err(refuse("이 문서와 맞출 수 없는 내역입니다."));
        }
        if amount.is_negative() || amount > tx.dec(LINE, line, "residual_currency")?.abs()? {
            return Err(refuse("'맞출 금액'은 0부터 남은 금액까지입니다."));
        }
        settle_with(tx, *document, line, amount)?;
        count = count.saturating_add(1);
    }
    if count == 0 {
        return Err(refuse("'맞출 금액'을 하나 이상 적어 주십시오."));
    }
    Ok(Outcome::Done)
}

/// Uses this much of the line for what the document has open, the earliest due first.
fn settle_with(tx: &mut Tx, document: i64, line: i64, amount: Dec) -> Res<()> {
    let mut rest = amount;
    for due in open_dues(tx, document)? {
        if rest.is_zero() {
            break;
        }
        let open = tx.dec(LINE, due, "residual_currency")?;
        let part = open.abs()?.min(rest);
        if part.is_zero() {
            continue;
        }
        if open.is_positive() {
            pair(tx, due, line, Some(part))?;
        } else {
            pair(tx, line, due, Some(part))?;
        }
        rest = rest.sub(part)?;
    }
    if !rest.is_zero() {
        return Err(refuse("'맞출 금액'의 합이 문서의 남은 금액보다 큽니다."));
    }
    Ok(())
}

/// The matches of an entry that can be undone.
fn matches_of(tx: &mut Tx, entry: i64) -> Res<Vec<i64>> {
    let own = field("debit_move_id")
        .eq(entry)
        .or(field("credit_move_id").eq(entry));
    tx.page(
        MODEL,
        &Query::new(own.and(field("is_exchange").eq(false))).order("date, id"),
    )
}

pub(crate) fn start_undo(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Vals> {
    let [entry] = ids else {
        return Ok(Vals::new());
    };
    tx.sudo(|tx| {
        let mut rows = Vec::new();
        for matched in matches_of(tx, *entry)? {
            let is_debit = tx.link(MODEL, matched, "debit_move_id")? == Some(*entry);
            let other = if is_debit {
                "credit_line_id"
            } else {
                "debit_line_id"
            };
            let line = tx.link(MODEL, matched, other)?;
            let line = line.ok_or_else(|| Error::Bug("a match with one side".to_string()))?;
            let number = tx.text(LINE, line, "number")?;
            let date = tx.date(MODEL, matched, "date")?;
            let date = date.map_or(String::new(), |date| date.to_string());
            let amount = tx.dec(MODEL, matched, "amount_currency")?;
            let amount = amount.grouped(money::digits(amount));
            rows.push(Cmd::Create(vals! {
                "id" => matched,
                "document" => format!("{number} ({date}, {amount})"),
                "undo" => true,
            }));
        }
        Ok(vals! { "rows" => rows })
    })
}

pub(crate) fn undo(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let [entry] = ids else {
        return Err(refuse("한 건씩 풀어 주십시오."));
    };
    let known = matches_of(tx, *entry)?;
    let mut chosen = Vec::new();
    for row in args.rows("rows") {
        let matched = row.int("id")?;
        if row.flag("undo") && known.contains(&matched) {
            chosen.push(matched);
        }
    }
    if chosen.is_empty() {
        return Err(refuse("풀 내역을 하나 이상 골라 주십시오."));
    }
    undo_matches(tx, &chosen)?;
    Ok(Outcome::Done)
}

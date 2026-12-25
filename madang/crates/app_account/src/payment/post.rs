use super::{MODEL, REVERSED};
use crate::entry::{self, LINE, MODEL as MOVE, sides};
use crate::{account, matching, partner, refuse};
use mbase::{Dec, Error, Res};
use mcalc::ledger::{self, Document, State};
use mcalc::money;
use mkernel::*;

pub(super) fn post(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    for id in ids {
        post_one(tx, *id)?;
    }
    Ok(match ids.len() {
        1 => Outcome::Done,
        count => Outcome::Notice(format!("{count}건을 전기했습니다.")),
    })
}

pub(crate) fn post_one(tx: &mut Tx, id: i64) -> Res<()> {
    let company = company_of(tx, id)?;
    check_day(tx, id)?;
    super::check_amounts(tx, &[id])?;
    tx.in_company(Some(company), |tx| {
        let entry = write_entry(tx, id, company)?;
        // The entry of a draft would post its payment.
        go(tx, id, State::Posted)?;
        entry::post(tx, &[entry])?;
        let mut lines = tx.links(MODEL, id, "document_ids.line_ids")?;
        if !lines.is_empty() {
            lines.extend(tx.links(MOVE, entry, "line_ids")?);
            matching::settle(tx, &lines)?;
        }
        Ok(())
    })
}

/// Money that nobody has seen yet is a plan, and stays a draft.
fn check_day(tx: &mut Tx, id: i64) -> Res<()> {
    match tx.date(MODEL, id, "date")? {
        Some(date) if date > tx.today() => Err(Error::Invalid(format!(
            "'날짜'가 {}입니다. 수금·지급은 그날이 되어야 전기할 수 있습니다.",
            date.korean()
        ))),
        _ => Ok(()),
    }
}

fn company_of(tx: &mut Tx, id: i64) -> Res<i64> {
    let company = tx.link(MODEL, id, "company_id")?;
    company.ok_or_else(|| refuse("'회사'를 정해 주십시오."))
}

fn go(tx: &mut Tx, id: i64, to: State) -> Res<()> {
    let from = tx.text(MODEL, id, "state")?;
    let from = ledger::from_code(&from).ok_or_else(|| refuse("알 수 없는 상태입니다."))?;
    ledger::check_move(Document::Entry, from, to)?;
    tx.set(MODEL, id, "state", ledger::code(to))
}

/// The entry of a payment that was posted before is written anew, so the number stays.
fn write_entry(tx: &mut Tx, id: i64, company: i64) -> Res<i64> {
    if tx.text(MODEL, id, "state")? != ledger::code(State::Draft) {
        return Err(refuse("초안만 전기할 수 있습니다."));
    }
    let lines = lines(tx, id, company)?;
    let vals = vals! {
        "journal_id" => tx.link(MODEL, id, "journal_id")?,
        "company_id" => company,
        "partner_id" => tx.link(MODEL, id, "partner_id")?,
        "date" => tx.get(MODEL, id, "date")?,
        "ref" => tx.text(MODEL, id, "memo")?,
    };
    match tx.link(MODEL, id, "move_id")? {
        Some(entry) => {
            let old = tx.links(MOVE, entry, "line_ids")?;
            tx.delete(LINE, &old)?;
            let lines: Vec<Cmd> = lines.into_iter().map(Cmd::Create).collect();
            tx.write(MOVE, &[entry], vals.set("line_ids", lines))?;
            Ok(entry)
        }
        None => {
            let entry = entry::create(tx, vals, lines)?;
            tx.set(MODEL, id, "move_id", entry)?;
            Ok(entry)
        }
    }
}

fn lines(tx: &mut Tx, id: i64, company: i64) -> Res<Vec<Vals>> {
    let is_in = tx.text(MODEL, id, "direction")? == "in";
    let is_customer = tx.text(MODEL, id, "role")? == "customer";
    let amount = tx.dec(MODEL, id, "amount")?;
    let booked = tx.dec(MODEL, id, "book_amount")?;
    let write_off = tx.dec(MODEL, id, "write_off")?;
    let currency = tx.link(MODEL, id, "currency_id")?;
    let books = tx.link(MODEL, id, "book_currency_id")?;
    let step = books.map_or(Ok(Dec::ONE), |books| app_base::currency::step(tx, books))?;
    let booked_off = money::round(write_off.mul_div(booked, amount)?, step)?;
    let memo = tx.text(MODEL, id, "memo")?;
    let partner = tx.link(MODEL, id, "commercial_id")?;
    let partner = partner.ok_or_else(|| refuse("'거래처'를 정해 주십시오."))?;
    let bank = tx.link(MODEL, id, "journal_id.account_id")?;
    let bank = bank.ok_or_else(|| refuse("분개장에 '기본 계정'을 정해 주십시오."))?;
    let kind = if is_in { "수금" } else { "지급" };
    let name = if memo.is_empty() {
        kind.to_string()
    } else {
        memo
    };
    // Money that comes in is a debit of the bank.
    let signed = |amount: Dec| if is_in { Ok(amount) } else { amount.neg() };

    let bank_currency = tx.link(MODEL, id, "journal_id.currency_id")?.or(books);
    let bank_amount = if bank_currency == currency {
        amount
    } else {
        booked
    };
    let line = |account: i64, name: &str, booked: Dec| -> Res<Vals> {
        let (debit, credit) = sides(booked)?;
        Ok(vals! {
            "account_id" => account,
            "partner_id" => partner,
            "name" => name,
            "debit" => debit,
            "credit" => credit,
        })
    };
    let mut lines = vec![
        line(bank, &name, signed(booked)?)?
            .set("sequence", 1)
            .set("currency_id", bank_currency)
            .set("amount_currency", signed(bank_amount)?),
    ];
    if !write_off.is_zero() {
        let account = tx.link(MODEL, id, "write_off_account_id")?;
        let account = account.ok_or_else(|| refuse("'차액 계정'을 정해 주십시오."))?;
        lines.push(line(account, "차액 정리", signed(booked_off)?)?.set("sequence", 2));
    }
    let account = partner::account(tx, partner, company, is_customer)?;
    let settled = signed(booked.add(booked_off)?)?.neg()?;
    let settled_currency = signed(amount.add(write_off)?)?.neg()?;
    lines.push(
        line(account, &name, settled)?
            .set("sequence", 3)
            .set("kind", "due")
            .set("due", tx.get(MODEL, id, "date")?)
            .set("currency_id", currency)
            .set("amount_currency", settled_currency),
    );
    Ok(lines)
}

pub(super) fn reset(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    for id in ids {
        if let Some(entry) = tx.link(MODEL, *id, "move_id")? {
            entry::unpost(tx, entry)?;
        }
        go(tx, *id, State::Draft)?;
    }
    Ok(Outcome::Done)
}

pub(super) fn cancel(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    for id in ids {
        if let Some(entry) = tx.link(MODEL, *id, "move_id")? {
            entry::give_up(tx, entry)?;
        }
        go(tx, *id, State::Cancelled)?;
    }
    Ok(Outcome::Done)
}

/// Its entry is taken back by another one.
pub(crate) fn take_back(tx: &mut Tx, id: i64) -> Res<()> {
    tx.set(MODEL, id, "state", REVERSED)
}

/// A payment that is posted says the same as its entry, also after it was taken back.
pub(super) fn check_posted(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let state = tx.text(MODEL, *id, "state")?;
        if state != ledger::code(State::Posted) && state != REVERSED {
            continue;
        }
        let is_same = match tx.link(MODEL, *id, "move_id")? {
            Some(entry) => is_same(tx, *id, entry)?,
            None => false,
        };
        if !is_same {
            return Err(refuse(if state == REVERSED {
                "되돌린 수금·지급은 고칠 수 없습니다. 새로 적어 주십시오."
            } else {
                "전기한 수금·지급은 고칠 수 없습니다. 먼저 초안으로 되돌려 주십시오."
            }));
        }
    }
    Ok(())
}

fn is_same(tx: &mut Tx, id: i64, entry: i64) -> Res<bool> {
    if tx.text(MOVE, entry, "state")? != ledger::code(State::Posted) {
        return Ok(false);
    }
    for name in ["date", "journal_id", "company_id", "commercial_id"] {
        if tx.get(MODEL, id, name)? != tx.get(MOVE, entry, name)? {
            return Ok(false);
        }
    }
    let is_in = tx.text(MODEL, id, "direction")? == "in";
    let write_off = tx.dec(MODEL, id, "write_off")?;
    let settled = tx.dec(MODEL, id, "amount")?.add(write_off)?;
    let currency = tx.link(MODEL, id, "currency_id")?;
    let bank = tx.link(MODEL, id, "journal_id.account_id")?;
    let mut other = tx.link(MODEL, id, "write_off_account_id")?;
    if write_off.is_zero() {
        other = None;
    }
    let booked = tx.dec(MODEL, id, "book_amount")?;
    let booked = if is_in { booked } else { booked.neg()? };
    let settled = if is_in { settled.neg()? } else { settled };
    for (place, line) in tx.links(MOVE, entry, "line_ids")?.into_iter().enumerate() {
        let account = tx.link(LINE, line, "account_id")?;
        let is_fine = if tx.text(LINE, line, "kind")? == "due" {
            let is_customer = tx.text(LINE, line, "account_id.type")? == account::RECEIVABLE;
            is_customer == (tx.text(MODEL, id, "role")? == "customer")
                && tx.link(LINE, line, "currency_id")? == currency
                && tx.dec(LINE, line, "amount_currency")? == settled
        } else if place == 0 {
            account == bank && tx.dec(LINE, line, "balance")? == booked
        } else {
            account == other
        };
        if !is_fine {
            return Ok(false);
        }
    }
    Ok(true)
}

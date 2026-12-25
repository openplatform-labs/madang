//! Posting: from here on an entry counts, and stays as it is.

mod days;
mod lines;
mod old;

use super::kind::Kind;
use super::{MODEL, company_of, refund, seal, write_up};
use crate::journal::number;
use crate::{matching, payment, refuse, settings};
use app_base::currency;
use mbase::{Date, Error, Res};
use mcalc::ledger::{self, Document, State};
use mkernel::*;
use old::Old;

pub(super) fn post(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    // Numbers follow the dates when several are posted together.
    let mut sorted: Vec<(Option<Date>, i64)> = Vec::new();
    for id in ids {
        sorted.push((tx.date(MODEL, *id, "date")?, *id));
    }
    sorted.sort();
    for (_, id) in sorted {
        // A payment that went back to a draft writes its entry anew.
        if let Some(payment) = tx.link(MODEL, id, "payment_id")?
            && tx.text(payment::MODEL, payment, "state")? == ledger::code(State::Draft)
        {
            payment::post::post_one(tx, payment)?;
            continue;
        }
        let company = company_of(tx, id)?;
        tx.in_company(Some(company), |tx| post_one(tx, id, company))?;
    }
    Ok(match ids.len() {
        1 => Outcome::Done,
        count => Outcome::Notice(format!("{count}건을 전기했습니다.")),
    })
}

fn post_one(tx: &mut Tx, id: i64, company: i64) -> Res<()> {
    let state = tx.text(MODEL, id, "state")?;
    let state = ledger::from_code(&state).ok_or_else(|| refuse("알 수 없는 상태입니다."))?;
    ledger::check_move(Document::Entry, state, State::Posted)?;
    let kind = Kind::of(tx, id)?;
    let old = Old::of(tx, id, kind)?;
    if kind.is_document() {
        prepare_document(tx, id, kind, &old)?;
    }
    let date = tx.date(MODEL, id, "date")?;
    let date = date.ok_or_else(|| refuse("'전표일'을 적어 주십시오."))?;
    settings::check_open(tx, company, date)?;
    if kind.is_document() {
        write_up::write(tx, id, kind, date, old.owed().filter(|_| kind.is_refund()))?;
    }
    lines::check(tx, id, kind, &old)?;
    // Nothing of a posted entry is computed any more, so these have to be there before.
    tx.read(MODEL, &[id], &["commercial_id", "due", "total"])?;
    let mut vals = vals! { "state" => ledger::code(State::Posted) };
    if tx.text(MODEL, id, "name")?.is_empty() {
        let journal = tx.link(MODEL, id, "journal_id")?;
        let journal = journal.ok_or_else(|| refuse("'분개장'을 정해 주십시오."))?;
        if !old.has_journal(journal) {
            number::check_used(tx, journal)?;
        }
        let number = number::next(tx, journal, kind.is_refund(), date)?;
        vals.put("name", number.name);
        vals.put("series", number.series);
        vals.put("number", number.number);
    }
    tx.write(MODEL, &[id], vals)?;
    seal::close(tx, id)?;
    settle_reversal(tx, id)
}

fn prepare_document(tx: &mut Tx, id: i64, kind: Kind, old: &Old) -> Res<()> {
    if tx.link(MODEL, id, "partner_id")?.is_none() {
        return Err(refuse("'거래처'를 정해 주십시오."));
    }
    if tx.date(MODEL, id, "invoice_date")?.is_none() {
        if !kind.is_sale() && !kind.is_refund() {
            return Err(refuse(
                "'작성일'에 거래처가 청구서를 쓴 날을 적어 주십시오.",
            ));
        }
        days::fill(tx, id)?;
    }
    days::check(tx, id, kind, old)?;
    refund::prepare(tx, id, kind)?;
    if tx.dec(MODEL, id, "total")?.is_negative() {
        return Err(Error::Invalid(format!(
            "합계가 0보다 작습니다. {}(으)로 만들어 주십시오.",
            kind.reversed().label()
        )));
    }
    if let Some(currency) = tx.link(MODEL, id, "currency_id")?
        && !old.currencies.contains(&currency)
        && !tx.flag(currency::MODEL, currency, "active")?
    {
        return Err(refuse("보관한 통화로는 전기할 수 없습니다."));
    }
    Ok(())
}

/// What takes back another entry is matched with it, as far as that is still open.
fn settle_reversal(tx: &mut Tx, id: i64) -> Res<()> {
    let Some(original) = tx.link(MODEL, id, "reversed_id")? else {
        return Ok(());
    };
    if tx.text(MODEL, original, "state")? != "posted" {
        return Ok(());
    }
    let mut lines = tx.links(MODEL, original, "line_ids")?;
    lines.extend(tx.links(MODEL, id, "line_ids")?);
    matching::settle(tx, &lines)?;
    Ok(())
}

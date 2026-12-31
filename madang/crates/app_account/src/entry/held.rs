//! What a customer holds back of an invoice, or we of a bill, until the work is taken over or its warranty is over. It is
//! owed from the start and stands on the same account as the rest, in a line of its own without a `due`. The day comes
//! later, and is kept beside the seal of the entry, for it changes nothing about the books.

use super::kind::Kind;
use super::{LINE, MODEL};
use crate::refuse;
use mbase::{Date, Error, Res};
use mkernel::*;

/// When what is due on this line has to be paid. `None` is what is held back and has no day yet.
pub(crate) fn day(tx: &mut Tx, line: i64) -> Res<Option<Date>> {
    match tx.date(LINE, line, "due")? {
        Some(due) => Ok(Some(due)),
        None => tx.date(LINE, line, "release_on"),
    }
}

pub(super) fn check(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let held = tx.dec(MODEL, *id, "held")?;
        if held.is_zero() {
            continue;
        }
        if !Kind::of(tx, *id)?.is_invoice() {
            return Err(refuse("유보금은 송장과 청구서에만 적습니다."));
        }
        if held.is_negative() || held > tx.dec(MODEL, *id, "total")? {
            return Err(refuse("유보금은 0 이상이고 합계보다 클 수 없습니다."));
        }
    }
    Ok(())
}

pub(super) fn keep(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(MODEL, *id, "state")? == "posted" {
            return Err(refuse(
                "전기한 송장의 유보금은 바꿀 수 없습니다. 초안으로 되돌린 뒤 고치십시오.",
            ));
        }
    }
    Ok(())
}

/// The open lines of an invoice that are held back.
fn open(tx: &mut Tx, id: i64) -> Res<Vec<i64>> {
    let open = field("move_id")
        .eq(id)
        .and(field("kind").eq("due"))
        .and(field("due").is_empty())
        .and(field("is_open").eq(true));
    tx.search(LINE, open)
}

/// Says when what these posted invoices and bills hold back has to be paid, also if another day was said before. Says for
/// how many of them there was something. Runs without the rights of the user.
pub fn release(tx: &mut Tx, ids: &[i64], date: Date) -> Res<usize> {
    tx.together(|tx| {
        tx.sudo(|tx| {
            let mut count = 0usize;
            for id in ids {
                let lines = open(tx, *id)?;
                if lines.is_empty() {
                    continue;
                }
                let written = tx.date(MODEL, *id, "invoice_date")?;
                if let Some(written) = written.filter(|written| date < *written) {
                    return Err(Error::Invalid(format!(
                        "유보금의 기한은 송장의 작성일({})보다 빠를 수 없습니다.",
                        written.korean()
                    )));
                }
                tx.write(LINE, &lines, vals! { "release_on" => date })?;
                tx.post(MODEL, *id, &format!("유보금 기한: {}", date.korean()))?;
                count = count.saturating_add(1);
            }
            Ok(count)
        })
    })
}

pub(super) fn release_action(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let Ok(date) = args.date("date") else {
        return Err(refuse("'기한'을 적으십시오."));
    };
    if release(tx, ids, date)? == 0 {
        return Err(refuse("남아 있는 유보금이 없습니다."));
    }
    Ok(Outcome::Done)
}

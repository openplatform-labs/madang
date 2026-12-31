//! Entries that take back others.

use super::kind::Kind;
use super::{LINE, MODEL, company_of, post, refund};
use crate::{matching, payment, refuse, settings};
use mbase::{Date, Dec, Error, Res};
use mkernel::*;

/// `mode` is `now`, which takes it back at once, or `draft`, which leaves a draft to change. `rows` say how much of
/// which item of an invoice comes back, each with an `id` and a `quantity`; without them it is all that is left.
pub(super) fn reverse(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let today = tx.today();
    let date = args.date("date").unwrap_or(today);
    let is_now = args.text("mode") != "draft";
    let reason = args.text("reason");
    let rows = args.has("rows").then(|| args.rows("rows"));
    let mut made = Vec::new();
    for id in ids {
        let entry = if Kind::of(tx, *id)?.is_document() {
            refund::make(tx, *id, date, rows.as_deref())?
        } else {
            check_untouched(tx, *id)?;
            match tx.link(MODEL, *id, "payment_id")? {
                Some(payment) if is_now => take_payment_back(tx, *id, payment, date)?,
                Some(_) => {
                    return Err(refuse(
                        "수금·지급의 전표는 초안으로 되돌릴 수 없습니다. 바로 전기하는 방법을 골라 주십시오.",
                    ));
                }
                None => mirror(tx, *id, date)?,
            }
        };
        if !reason.is_empty() {
            tx.set(MODEL, entry, "note", reason.as_str())?;
        }
        let own = tx.text(MODEL, *id, "name")?;
        tx.post(
            MODEL,
            *id,
            &format!("되돌리는 전표를 만들었습니다. {reason}"),
        )?;
        tx.post(MODEL, entry, &format!("{own}을(를) 되돌립니다. {reason}"))?;
        made.push(entry);
    }
    if is_now {
        post(tx, &made)?;
    }
    Ok(match made.as_slice() {
        [entry] => Outcome::open(MODEL, *entry),
        _ => Outcome::Notice(format!("되돌리는 전표 {}건을 만들었습니다.", made.len())),
    })
}

/// Taken back twice, it would stand in the books the other way round.
fn check_untouched(tx: &mut Tx, id: i64) -> Res<()> {
    check_payment_kept(tx, id)?;
    let back = field("reversed_id")
        .eq(id)
        .and(field("state").ne("cancelled"));
    if let Some(back) = tx.find(MODEL, back)? {
        let name = tx.text(MODEL, id, "name")?;
        let back = tx.label(MODEL, back)?;
        return Err(Error::Invalid(format!(
            "{name}은(는) 이미 되돌렸습니다: {back}"
        )));
    }
    Ok(())
}

/// The payment is gone with its matches, so what it paid is open again. In a closed period nothing can be written any
/// more, so it is taken back on the first day after it.
fn take_payment_back(tx: &mut Tx, id: i64, payment: i64, date: Date) -> Res<i64> {
    check_day(tx, id, date)?;
    let company = company_of(tx, id)?;
    let date = settings::open_day(tx, company, date)?;
    let own = field("debit_move_id")
        .eq(id)
        .or(field("credit_move_id").eq(id));
    let matches = tx.search(matching::MODEL, own.and(field("is_exchange").eq(false)))?;
    matching::release(tx, &matches)?;
    let back = mirror(tx, id, date)?;
    payment::post::take_back(tx, payment)?;
    Ok(back)
}

/// Money can't go back before it came, nor ahead of today. An old payment may be ahead itself.
fn check_day(tx: &mut Tx, id: i64, date: Date) -> Res<()> {
    let today = tx.today();
    let own = tx.date(MODEL, id, "date")?.unwrap_or(today);
    if date < own {
        return Err(Error::Invalid(format!(
            "수금·지급을 적은 날보다 먼저 되돌릴 수 없습니다. 날짜를 {}이나 그 뒤로 적어 주십시오.",
            own.korean()
        )));
    }
    if date > today.max(own) {
        return Err(Error::Invalid(format!(
            "'날짜'가 {}입니다. 수금·지급은 그날이 되어야 되돌릴 수 있습니다.",
            date.korean()
        )));
    }
    Ok(())
}

/// Refuses to touch the entry that has taken a payment back: the payment would be there again and still say otherwise.
pub(crate) fn check_payment_kept(tx: &mut Tx, id: i64) -> Res<()> {
    let is_payback = match tx.link(MODEL, id, "reversed_id")? {
        Some(original) => tx.link(MODEL, original, "payment_id")?.is_some(),
        None => false,
    };
    if is_payback {
        return Err(refuse(
            "수금·지급을 되돌린 전표는 그대로 둡니다. 수금이나 지급을 새로 적어 주십시오.",
        ));
    }
    Ok(())
}

/// A draft with debit and credit exchanged.
pub(crate) fn mirror(tx: &mut Tx, id: i64, date: Date) -> Res<i64> {
    let mut lines = Vec::new();
    for line in tx.links(MODEL, id, "line_ids")? {
        let foreign = tx.dec(LINE, line, "amount_currency")?;
        let mut vals = vals! {
            "debit" => tx.dec(LINE, line, "credit")?,
            "credit" => tx.dec(LINE, line, "debit")?,
            "amount_currency" => foreign.neg()?,
            "mirror_of_id" => line,
        };
        for name in [
            "sequence",
            "name",
            "account_id",
            "partner_id",
            "currency_id",
        ] {
            vals.put(name, tx.get(LINE, line, name)?);
        }
        let base = tx.dec(LINE, line, "tax_base")?;
        if base != Dec::ZERO {
            vals.put("tax_base", base.neg()?);
        }
        vals.put("tax_id", tx.get(LINE, line, "tax_id")?);
        lines.push(vals);
    }
    let vals = vals! {
        "journal_id" => tx.link(MODEL, id, "journal_id")?,
        "company_id" => tx.link(MODEL, id, "company_id")?,
        "partner_id" => tx.link(MODEL, id, "partner_id")?,
        "date" => date,
        "reversed_id" => id,
        "origin" => tx.text(MODEL, id, "name")?,
    };
    super::create(tx, vals, lines)
}

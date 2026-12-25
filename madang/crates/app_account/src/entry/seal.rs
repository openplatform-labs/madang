//! A posted entry never changes. When it is posted, a fingerprint of everything that the books count on is stored with
//! it, and every later change has to leave that the same. It holds against our own code too, and `Db::audit` checks it.

use super::{LINE, MODEL};
use mbase::crypto::{sha256, to_hex};
use mbase::{Dec, Error, Res};
use mcalc::ledger;
use mkernel::{Tx, Value};

const HEAD: [&str; 10] = [
    "name",
    "date",
    "kind",
    "journal_id",
    "company_id",
    "partner_id",
    "currency_id",
    "untaxed",
    "tax",
    "total",
];

/// What the first version of the seal didn't cover.
const TERMS: [&str; 3] = ["invoice_date", "term_id", "due"];
/// How the seals with `TERMS` start. Those that were stored before have no mark and stay as they are.
const MARK: &str = "2:";

const LINES: [&str; 20] = [
    "kind",
    "account_id",
    "partner_id",
    "debit",
    "credit",
    "currency_id",
    "amount_currency",
    "due",
    "tax_id",
    "tax_base",
    "item_of",
    "product_id",
    "quantity",
    "unit_id",
    "unit_price",
    "discount",
    "tax_ids",
    "untaxed",
    "tax",
    "total",
];

/// `state`, `seal` and everything above.
pub(super) const DEPENDS: &[&str] = &[
    "state",
    "seal",
    "name",
    "date",
    "kind",
    "journal_id",
    "company_id",
    "partner_id",
    "currency_id",
    "untaxed",
    "tax",
    "total",
    "invoice_date",
    "term_id",
    "due",
    "line_ids.kind",
    "line_ids.account_id",
    "line_ids.partner_id",
    "line_ids.debit",
    "line_ids.credit",
    "line_ids.currency_id",
    "line_ids.amount_currency",
    "line_ids.due",
    "line_ids.tax_id",
    "line_ids.tax_base",
    "line_ids.item_of",
    "line_ids.product_id",
    "line_ids.quantity",
    "line_ids.unit_id",
    "line_ids.unit_price",
    "line_ids.discount",
    "line_ids.tax_ids",
    "line_ids.untaxed",
    "line_ids.tax",
    "line_ids.total",
];

/// Closes an entry that was just posted.
pub(super) fn close(tx: &mut Tx, id: i64) -> Res<()> {
    let seal = fingerprint(tx, id, true)?;
    tx.set(MODEL, id, "seal", seal)
}

pub(super) fn check(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let seal = tx.text(MODEL, *id, "seal")?;
        if tx.text(MODEL, *id, "state")? != "posted" {
            if !seal.is_empty() {
                return Err(changed(tx, *id)?);
            }
            continue;
        }
        if fingerprint(tx, *id, seal.starts_with(MARK))? != seal {
            return Err(changed(tx, *id)?);
        }
        check_lines(tx, *id)?;
    }
    Ok(())
}

fn changed(tx: &mut Tx, id: i64) -> Res<Error> {
    let name = tx.text(MODEL, id, "name")?;
    Ok(Error::Invalid(format!(
        "전기된 전표({name})는 고칠 수 없습니다. 초안으로 되돌리거나 환불·역분개를 하십시오."
    )))
}

fn fingerprint(tx: &mut Tx, id: i64, has_terms: bool) -> Res<String> {
    let mut text = String::new();
    describe(tx, MODEL, id, &HEAD, &mut text)?;
    if has_terms {
        describe(tx, MODEL, id, &TERMS, &mut text)?;
    }
    let mut lines = tx.links(MODEL, id, "line_ids")?;
    lines.sort();
    for line in lines {
        describe(tx, LINE, line, &LINES, &mut text)?;
    }
    let print = to_hex(&sha256(text.as_bytes()));
    Ok(if has_terms {
        format!("{MARK}{print}")
    } else {
        print
    })
}

/// This text is part of the stored fingerprints, so it must stay the same in every later version.
fn describe(tx: &mut Tx, model: &str, id: i64, names: &[&str], out: &mut String) -> Res<()> {
    out.push_str(&format!("{id}"));
    for name in names {
        let value = match tx.get(model, id, name)? {
            Value::Null => String::new(),
            Value::Bool(value) => value.to_string(),
            Value::Int(value) => value.to_string(),
            Value::Dec(value) => value.to_string(),
            Value::Text(value) => value,
            Value::Date(value) => value.to_string(),
            Value::DateTime(value) => value.to_string(),
            Value::Ref(id) => id.to_string(),
            Value::Refs(ids) => {
                let ids: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
                ids.join(",")
            }
        };
        out.push_str(&format!("|{name}={value}"));
    }
    out.push('\n');
    Ok(())
}

fn check_lines(tx: &mut Tx, id: i64) -> Res<()> {
    let mut sides = Vec::new();
    for line in tx.links(MODEL, id, "line_ids")? {
        let debit = tx.dec(LINE, line, "debit")?;
        let credit = tx.dec(LINE, line, "credit")?;
        sides.push((debit, credit));
        let balance = debit.sub(credit)?;
        let amount = tx.dec(LINE, line, "amount_currency")?;
        let is_own =
            tx.link(LINE, line, "currency_id")? == tx.link(LINE, line, "company_currency_id")?;
        let is_opposite = |one: Dec, other: Dec| one.is_positive() && other.is_negative();
        let is_fine = if is_own {
            amount == balance
        } else {
            !is_opposite(amount, balance) && !is_opposite(balance, amount)
        };
        let has_both = !debit.is_zero() && !credit.is_zero();
        if !is_fine || has_both {
            let name = tx.text(LINE, line, "name")?;
            return Err(Error::Invalid(format!(
                "'{name}' 줄의 차변, 대변, 외화 금액이 서로 맞지 않습니다."
            )));
        }
    }
    ledger::check_balanced(&sides)
}

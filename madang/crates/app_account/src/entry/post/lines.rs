//! What the lines of an entry need before it can be posted.

use super::old::Old;
use crate::entry::kind::Kind;
use crate::entry::{LINE, MODEL};
use crate::{account, refuse, tax};
use app_base::partner;
use mbase::{Error, Res};
use mkernel::*;

/// Every line needs an account that can take it, and taxes that are in use.
pub(super) fn check(tx: &mut Tx, id: i64, kind: Kind, old: &Old) -> Res<()> {
    let lines = tx.links(MODEL, id, "line_ids")?;
    let mut count = 0usize;
    for line in lines {
        let role = tx.text(LINE, line, "kind")?;
        if matches!(role.as_str(), "section" | "note") {
            continue;
        }
        // An invoice takes back a down payment with one item, and sells something new with the others.
        let is_new =
            kind.is_invoice() && role == "item" && tx.link(LINE, line, "refund_of")?.is_none();
        for tax in taxes(tx, line)? {
            if is_new || !old.taxes.contains(&tax) {
                tax::check_used(tx, tax)?;
            }
        }
        count = count.saturating_add(1);
        let Some(account) = tx.link(LINE, line, "account_id")? else {
            let name = tx.text(LINE, line, "name")?;
            return Err(Error::Invalid(format!(
                "'{name}' 줄의 계정과목을 정해 주십시오."
            )));
        };
        let label = tx.text(account::MODEL, account, "label")?;
        if is_new || !old.has_account(account) {
            account::check_used(tx, account)?;
        }
        let own = tx.link(account::MODEL, account, "currency_id")?;
        if own.is_some() && own != tx.link(LINE, line, "currency_id")? {
            return Err(Error::Invalid(format!(
                "계정과목 '{label}'에는 그 계정의 통화로만 적을 수 있습니다."
            )));
        }
        let owes = tx.text(account::MODEL, account, "type")?;
        if owes == account::RECEIVABLE || owes == account::PAYABLE {
            if role == "item" && tx.link(LINE, line, "item_of")?.is_some() {
                return Err(Error::Invalid(format!(
                    "'{label}'은(는) 품목의 계정과목으로 쓸 수 없습니다."
                )));
            }
            complete_partner(tx, line, &label)?;
        }
    }
    if count < 2 && !kind.is_document() {
        return Err(refuse("전표에는 줄이 둘 이상 있어야 합니다."));
    }
    if count == 0 {
        return Err(refuse("'품목'을 하나 이상 적어 주십시오."));
    }
    Ok(())
}

/// What somebody owes is kept for the partner at the top, with a day when it is due.
fn complete_partner(tx: &mut Tx, line: i64, account: &str) -> Res<()> {
    let Some(partner) = tx.link(LINE, line, "partner_id")? else {
        return Err(Error::Invalid(format!(
            "계정과목 '{account}'의 줄에는 거래처가 있어야 합니다."
        )));
    };
    let top = tx.link(partner::MODEL, partner, "commercial_id")?;
    if top != Some(partner) {
        tx.set(LINE, line, "partner_id", Value::from(top))?;
    }
    // What is held back of an invoice has no day yet.
    if tx.date(LINE, line, "due")?.is_none() && tx.text(LINE, line, "kind")? != "due" {
        let date = tx.date(LINE, line, "date")?;
        tx.set(LINE, line, "due", Value::from(date))?;
    }
    Ok(())
}

/// Its taxes, and those that they are made of.
fn taxes(tx: &mut Tx, line: i64) -> Res<Vec<i64>> {
    let mut taxes = tx.links(LINE, line, "tax_ids")?;
    taxes.extend(tx.links(LINE, line, "tax_ids.member_ids")?);
    taxes.extend(tx.link(LINE, line, "tax_id")?);
    Ok(taxes)
}

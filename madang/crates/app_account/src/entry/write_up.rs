//! The ledger lines of an invoice: what its items say in debit and credit, one line for each tax, and one for each
//! part that is due.

use super::kind::Kind;
use super::{LINE, MODEL, amounts, company_of, sides};
use crate::{partner, refuse, tax, term};
use app_base::currency;
use mbase::{Date, Dec, Error, Res};
use mcalc::tax::Document;
use mkernel::*;

/// An invoice that is about to be written into the books.
struct Paper<'a> {
    kind: Kind,
    document: &'a Document,
    /// When which part is due, and without a day what is held back.
    parts: &'a [(Option<Date>, Dec)],
    currency: i64,
    /// The currency of the books.
    own: i64,
    /// The day of the rate.
    from: Date,
}

/// An amount in the currency of the document, and in that of the books.
type Booked = (Dec, Dec);

struct Figures {
    items: Vec<Booked>,
    taxes: Vec<Booked>,
    dues: Vec<Booked>,
}

/// `owed` is the account for what is due, if it isn't that of the partner.
pub(super) fn write(tx: &mut Tx, id: i64, kind: Kind, date: Date, owed: Option<i64>) -> Res<()> {
    let company = company_of(tx, id)?;
    let currency = tx.link(MODEL, id, "currency_id")?;
    let currency = currency.ok_or_else(|| refuse("'통화'를 정해 주십시오."))?;
    let own = currency::of_company(tx)?;
    let from = tx.date(MODEL, id, "invoice_date")?.unwrap_or(date);
    let Some((items, document)) = amounts::of_document(tx, id)? else {
        return Err(refuse("'품목'을 하나 이상 적어 주십시오."));
    };
    check_taxes(tx, &document, currency == own)?;
    let parts = parts(tx, id, &document, currency, from)?;
    let partner = tx.link(MODEL, id, "commercial_id")?;
    let partner = partner.ok_or_else(|| refuse("'거래처'를 정해 주십시오."))?;
    let paper = Paper {
        kind,
        document: &document,
        parts: &parts,
        currency,
        own,
        from,
    };
    let figures = paper.figures(tx)?;
    for (item, booked) in items.iter().zip(&figures.items) {
        tx.write(LINE, &[*item], amounts_of(*booked)?)?;
    }
    let mut rows = paper.taxes(tx, &figures)?;
    let account = match owed {
        Some(account) => account,
        None => partner::account(tx, partner, company, kind.is_sale())?,
    };
    rows.extend(paper.dues(account, &figures)?);
    let rows = rows.into_iter().map(|row| {
        row.set("move_id", id)
            .set("partner_id", partner)
            .set("currency_id", currency)
    });
    tx.create_many(LINE, rows.collect())?;
    let rate = if currency == own {
        String::new()
    } else {
        rate_text(tx, currency, own, from)?
    };
    let last = parts
        .iter()
        .filter_map(|(due, _)| *due)
        .max()
        .unwrap_or(from);
    tx.write(MODEL, &[id], vals! { "due" => last, "rate_text" => rate })
}

impl Paper<'_> {
    /// Items and taxes stand on one side, what is due on the other. Each side comes to the converted total.
    fn figures(&self, tx: &mut Tx) -> Res<Figures> {
        let untaxed = self.document.lines.iter().map(|line| line.untaxed);
        let taxes = self.document.taxes.iter().map(|share| share.amount);
        let mut items = self.booked(tx, untaxed.chain(taxes).collect())?;
        let taxes = items.split_off(self.document.lines.len().min(items.len()));
        let mut owed = Vec::new();
        for (_, amount) in self.parts {
            owed.push(amount.neg()?);
        }
        Ok(Figures {
            items,
            taxes,
            dues: self.booked(tx, owed)?,
        })
    }

    fn booked(&self, tx: &mut Tx, mut side: Vec<Dec>) -> Res<Vec<Booked>> {
        if !self.kind.has_debit_items() {
            for amount in &mut side {
                *amount = amount.neg()?;
            }
        }
        let balances = if self.currency == self.own {
            side.clone()
        } else {
            currency::convert_all(tx, &side, self.currency, self.own, self.from)?
        };
        Ok(side.into_iter().zip(balances).collect())
    }

    /// One line for each tax.
    fn taxes(&self, tx: &mut Tx, figures: &Figures) -> Res<Vec<Vals>> {
        let mut rows = Vec::new();
        for (share, booked) in self.document.taxes.iter().zip(&figures.taxes) {
            let base = tax_base(self.document, share.tax, &figures.items)?;
            // The items show the base in the currency of the document; what they don't have comes from other taxes.
            let rest = share.base.sub(untaxed_with(self.document, share.tax)?)?;
            let rest = currency::convert(tx, rest, self.currency, self.own, self.from)?;
            let rest = if self.kind.has_debit_items() {
                rest
            } else {
                rest.neg()?
            };
            let row = amounts_of(*booked)?
                .set("kind", "tax")
                .set("sequence", 1000)
                .set("name", tx.text(tax::MODEL, share.tax, "name")?)
                .set("account_id", tx.link(tax::MODEL, share.tax, "account_id")?)
                .set("tax_id", share.tax)
                .set("tax_base", base.add(rest)?);
            rows.push(row);
        }
        Ok(rows)
    }

    /// One line for each part that is due.
    fn dues(&self, account: i64, figures: &Figures) -> Res<Vec<Vals>> {
        let count = self.parts.iter().filter(|(due, _)| due.is_some()).count();
        let label = self.kind.label();
        let mut rows = Vec::new();
        for (number, ((due, _), booked)) in self.parts.iter().zip(&figures.dues).enumerate() {
            let name = match (due, count) {
                (None, _) => format!("{label} 유보금"),
                (_, 1) => label.to_string(),
                _ => format!("{label} {}/{count}", number.saturating_add(1)),
            };
            let row = amounts_of(*booked)?
                .set("kind", "due")
                .set("sequence", 2000)
                .set("name", name)
                .set("account_id", account)
                .set("due", *due);
            rows.push(row);
        }
        Ok(rows)
    }
}

fn amounts_of((amount, balance): Booked) -> Res<Vals> {
    let (debit, credit) = sides(balance)?;
    Ok(vals! { "debit" => debit, "credit" => credit, "amount_currency" => amount })
}

/// When which part is due. A term says it for each part; without one there is the day on the document. What is held back
/// comes last and has no day, until somebody says it with `held::release`.
fn parts(
    tx: &mut Tx,
    id: i64,
    document: &Document,
    currency: i64,
    from: Date,
) -> Res<Vec<(Option<Date>, Dec)>> {
    let held = tx.dec(MODEL, id, "held")?;
    let now = document.total.sub(held)?;
    let mut parts = Vec::new();
    if !now.is_zero() {
        parts = due_parts(tx, id, now, currency, from)?;
    }
    if !held.is_zero() {
        parts.push((None, held));
    }
    Ok(parts)
}

fn due_parts(
    tx: &mut Tx,
    id: i64,
    total: Dec,
    currency: i64,
    from: Date,
) -> Res<Vec<(Option<Date>, Dec)>> {
    let Some(term) = tx.link(MODEL, id, "term_id")? else {
        let due = tx.date(MODEL, id, "due")?.unwrap_or(from);
        return Ok(vec![(Some(due), total)]);
    };
    let mut parts = Vec::new();
    for part in term::installments(tx, Some(term), total, currency, from)? {
        if !part.amount.is_zero() {
            parts.push((Some(part.due), part.amount));
        }
    }
    Ok(parts)
}

/// An amount for each unit is in the currency of the books.
fn check_taxes(tx: &mut Tx, document: &Document, is_own: bool) -> Res<()> {
    for share in &document.taxes {
        if !is_own && tx.text(tax::MODEL, share.tax, "kind")? == "fixed" {
            let name = tx.text(tax::MODEL, share.tax, "name")?;
            return Err(Error::Invalid(format!(
                "수량마다 금액이 정해진 세금 '{name}'은(는) 회사 통화로 적은 문서에만 쓸 수 있습니다."
            )));
        }
    }
    Ok(())
}

/// The balances of the items with this tax, so that the VAT report and the ledger show the same.
fn tax_base(document: &Document, tax: i64, items: &[Booked]) -> Res<Dec> {
    let mut base = Dec::ZERO;
    for (line, (_, balance)) in document.lines.iter().zip(items) {
        if line.taxes.iter().any(|share| share.tax == tax) {
            base = base.add(*balance)?;
        }
    }
    Ok(base)
}

fn untaxed_with(document: &Document, tax: i64) -> Res<Dec> {
    let mut sum = Dec::ZERO;
    for line in &document.lines {
        if line.taxes.iter().any(|share| share.tax == tax) {
            sum = sum.add(line.untaxed)?;
        }
    }
    Ok(sum)
}

fn rate_text(tx: &mut Tx, currency: i64, own: i64, date: Date) -> Res<String> {
    let rate = currency::rate(tx, currency, date)?;
    let foreign = tx.text(currency::MODEL, currency, "name")?;
    let own = tx.text(currency::MODEL, own, "name")?;
    let units = rate.units.grouped(0);
    let value = rate.value.grouped(mcalc::money::digits(rate.value));
    let noted = rate.date.map_or(String::new(), |date| format!(" ({date})"));
    Ok(format!("{units} {foreign} = {value} {own}{noted}"))
}

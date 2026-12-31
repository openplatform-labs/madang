//! Paying invoices and bills: one payment for each partner and currency, matched at once.

use super::MODEL;
use super::post::post_one;
use crate::entry::{self, Kind, LINE, MODEL as MOVE};
use crate::{journal, matching, refuse, settings};
use mbase::{Dec, Res};
use mkernel::*;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Payee {
    company: i64,
    partner: i64,
    currency: i64,
    is_sale: bool,
}

struct Bundle {
    documents: Vec<i64>,
    /// Above zero is what we get. Refunds take away.
    open: Dec,
    /// How much of it is held back, and nobody has said until when.
    held: Dec,
}

impl Bundle {
    /// What is to be paid now. Only if nothing else is left, it is what was held back.
    fn usual(&self) -> Res<Dec> {
        let now = self.open.sub(self.held)?;
        let is_same_way = now.is_positive() == self.open.is_positive();
        let usual = if now.is_zero() || !is_same_way {
            self.open
        } else {
            now
        };
        usual.abs()
    }
}

fn bundles(tx: &mut Tx, ids: &[i64]) -> Res<BTreeMap<Payee, Bundle>> {
    let mut found: BTreeMap<Payee, Bundle> = BTreeMap::new();
    for id in ids {
        let missing = || refuse("거래처나 통화가 없는 문서입니다.");
        let payee = Payee {
            company: tx.link(MOVE, *id, "company_id")?.ok_or_else(missing)?,
            partner: tx.link(MOVE, *id, "commercial_id")?.ok_or_else(missing)?,
            currency: tx.link(MOVE, *id, "currency_id")?.ok_or_else(missing)?,
            is_sale: Kind::of(tx, *id)?.is_sale(),
        };
        let (mut open, mut held) = (Dec::ZERO, Dec::ZERO);
        for line in tx.links(MOVE, *id, "line_ids")? {
            if tx.text(LINE, line, "kind")? == "due" {
                let rest = tx.dec(LINE, line, "residual_currency")?;
                open = open.add(rest)?;
                if entry::held::day(tx, line)?.is_none() {
                    held = held.add(rest)?;
                }
            }
        }
        let bundle = found.entry(payee).or_insert(Bundle {
            documents: Vec::new(),
            open: Dec::ZERO,
            held: Dec::ZERO,
        });
        bundle.documents.push(*id);
        bundle.open = bundle.open.add(open)?;
        bundle.held = bundle.held.add(held)?;
    }
    Ok(found)
}

/// What the dialog starts with. The amount can only be chosen if there will be one payment.
pub(crate) fn start(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Vals> {
    tx.sudo(|tx| {
        let bundles = bundles(tx, ids)?;
        let mut vals = Vals::new();
        let mut single = bundles.values();
        if let (Some(bundle), None) = (single.next(), single.next()) {
            vals.put("amount", bundle.usual()?);
            vals.put("memo", numbers(tx, &bundle.documents)?);
        }
        Ok(vals)
    })
}

/// Numbers that the partner knows, three at most.
fn numbers(tx: &mut Tx, documents: &[i64]) -> Res<String> {
    let mut names = Vec::new();
    for document in documents.iter().take(3) {
        let theirs = tx.text(MOVE, *document, "ref")?;
        names.push(if theirs.is_empty() {
            tx.text(MOVE, *document, "name")?
        } else {
            theirs
        });
    }
    Ok(names.join(", "))
}

/// `date`, `journal`, `amount` (or everything that is due), `book_amount` for a foreign currency, `rest` with `open` or
/// `close`, `account` for what is closed, and `memo` (or the numbers of the documents).
pub(crate) fn run(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let bundles = bundles(tx, ids)?;
    let is_single = bundles.len() == 1;
    let amount = args.dec("amount").ok().filter(|_| is_single);
    let booked = args.dec("book_amount").ok().filter(|_| is_single);
    let mut made = Vec::new();
    for (payee, bundle) in &bundles {
        if bundle.open.is_zero() {
            // Invoices and refunds that cancel each other out need no money.
            settle_documents(tx, &bundle.documents)?;
            continue;
        }
        let usual = bundle.usual()?;
        let paid = amount.unwrap_or(usual);
        // Whoever pays more than is due pays some of what is held back.
        let open = if paid > usual {
            bundle.open.abs()?
        } else {
            usual
        };
        if !paid.is_positive() {
            return Err(refuse("'금액'은 0보다 커야 합니다."));
        }
        let is_in = bundle.open.is_positive();
        let mut memo = args.text("memo").to_string();
        if memo.is_empty() {
            memo = numbers(tx, &bundle.documents)?;
        }
        let mut vals = vals! {
            "direction" => if is_in { "in" } else { "out" },
            "role" => if payee.is_sale { "customer" } else { "vendor" },
            "partner_id" => payee.partner,
            "company_id" => payee.company,
            "currency_id" => payee.currency,
            "amount" => paid,
            "memo" => memo,
            "document_ids" => bundle.documents.clone(),
        };
        if let Ok(date) = args.date("date") {
            vals.put("date", date);
        }
        if let Ok(journal) = args.link("journal") {
            vals.put("journal_id", journal);
        }
        if let Some(booked) = booked {
            vals.put("book_amount", booked);
        }
        let rest = open.sub(paid)?;
        if args.text("rest") == "close" && !rest.is_zero() {
            let account = match args.link("account") {
                Ok(account) => account,
                Err(_) => settings::link(tx, payee.company, "fee_id")?,
            };
            vals.put("write_off", rest);
            vals.put("write_off_account_id", account);
        }
        // Its documents have to be open when it is made, and that is checked at the end of the attempt.
        let payment = tx.attempt(|tx| tx.create(MODEL, vals))?;
        post_one(tx, payment)?;
        made.push(payment);
    }
    Ok(match (made.as_slice(), ids) {
        ([_], [_]) => Outcome::Done,
        ([], _) => Outcome::Notice("송장과 환불을 서로 맞추었습니다.".to_string()),
        _ => Outcome::Notice(format!("{}건을 적고 문서와 맞추었습니다.", made.len())),
    })
}

fn settle_documents(tx: &mut Tx, documents: &[i64]) -> Res<()> {
    let mut lines = Vec::new();
    for document in documents {
        lines.extend(tx.links(MOVE, *document, "line_ids")?);
    }
    matching::settle(tx, &lines)?;
    Ok(())
}

/// For the default of the dialog.
pub(crate) fn usual_journal(tx: &mut Tx) -> Res<Input> {
    let Some(company) = tx.company() else {
        return Ok(Value::Null.into());
    };
    let mut found = journal::first(tx, company, "bank")?;
    if found.is_none() {
        found = journal::first(tx, company, "cash")?;
    }
    Ok(found.map_or(Value::Null, Value::Ref).into())
}

//! How much a customer may owe us. What counts is what they haven't paid yet and what we have promised without an invoice.
//! Nothing is refused because of it: whoever confirms learns of it first, and what confirms by itself waits for somebody.

use crate::order::{self, CONFIRMED, MODEL, QUOTATION};
use crate::refuse;
use app_account::{account, entry};
use app_base::{currency, partner};
use app_crm::MANAGER;
use mbase::{Dec, Error, Res};
use mkernel::*;
use mui::*;

/// Whether there is a limit at all: one of nothing is one as well.
pub const LIMITED: &str = "has_credit_limit";
pub const LIMIT: &str = "credit_limit";
/// The field of an order that isn't confirmed yet.
pub const OVER: &str = "is_over_credit";
/// Orders with something left to invoice. Of the others an invoice says what is owed.
const OPEN: [&str; 3] = ["waiting", "due", "claims"];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    let who = [MANAGER, app_account::MANAGER];
    b.extend(partner::MODEL)
        .field(
            LIMITED,
            boolean("여신 한도를 둠")
                .groups(&who)
                .no_copy()
                .tracked()
                .help("끄면 한도를 보지 않습니다."),
        )
        .field(
            LIMIT,
            money("여신 한도", "book_currency_id")
                .groups(&who)
                .no_copy()
                .tracked()
                .help("받지 못한 돈과, 확정했지만 청구하지 않은 주문을 더한 것의 한도입니다. 넘으면 고객 사이트의 주문은 담당자를 기다리고, 담당자가 확정할 때에는 먼저 묻습니다."),
        )
        .field(
            "credit_used",
            money("쓴 여신", "book_currency_id")
                .compute(used_of_all, &["commercial_id", "book_currency_id"])
                .groups(&who),
        )
        .constraint(&[LIMITED, LIMIT], check)
        .done()?;
    b.extend(MODEL)
        .field(
            OVER,
            boolean("여신 한도를 넘음").compute(
                over_of_all,
                &["state", "total", "commercial_id", "company_id"],
            ),
        )
        .done()
}

fn check(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.dec(partner::MODEL, *id, LIMIT)?.is_negative() {
            return Err(refuse("'여신 한도'는 0보다 작을 수 없습니다."));
        }
    }
    Ok(())
}

fn used_of_all(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let company = tx.company();
    for id in ids {
        let customer = tx.link(partner::MODEL, *id, "commercial_id")?;
        let used = match (customer, company) {
            (Some(customer), Some(company)) => used(tx, customer, company)?,
            _ => Dec::ZERO,
        };
        tx.assign(partner::MODEL, *id, "credit_used", used)?;
    }
    Ok(())
}

fn over_of_all(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let state = tx.text(MODEL, *id, "state")?;
        let is_over = QUOTATION.contains(&state.as_str()) && would_exceed(tx, *id)?;
        tx.assign(MODEL, *id, OVER, is_over)?;
    }
    Ok(())
}

/// What `customer`, a partner at the top, has used of their limit at `company`, in its currency.
pub fn used(tx: &mut Tx, customer: i64, company: i64) -> Res<Dec> {
    tx.sudo(|tx| {
        let own = |path: &str| {
            field("company_id")
                .eq(company)
                .and(field(path).eq(customer))
        };
        let owed = own("partner_id")
            .and(field("is_open").eq(true))
            .and(field("account_type").eq(account::RECEIVABLE));
        let mut sum = Dec::ZERO;
        for group in tx.group(entry::LINE, owed, &["company_id"], &["residual"])? {
            sum = sum.add(group.sums.first().copied().unwrap_or_default())?;
        }
        let promised = own("commercial_id")
            .and(field("state").eq(CONFIRMED))
            .and(field("invoice_state").is_in(OPEN));
        sum = sum.add(in_books(
            tx,
            MODEL,
            company,
            promised,
            &["total", "invoiced_total"],
        )?)?;
        // An order counts these as invoiced, and the books don't have them yet.
        let drafts = own("commercial_id")
            .and(field("state").eq("draft"))
            .and(field("kind").eq("sale_invoice"));
        sum.add(in_books(tx, entry::MODEL, company, drafts, &["total"])?)
    })
}

/// The sum of the first field without that of the second, in the currency of the company and at the rates of today.
fn in_books(tx: &mut Tx, model: &str, company: i64, domain: Domain, sums: &[&str]) -> Res<Dec> {
    let mut all = Dec::ZERO;
    for group in tx.group(model, domain, &["currency_id"], sums)? {
        let mut sums = group.sums.iter().copied();
        let whole = sums.next().unwrap_or_default();
        let left = whole.sub(sums.next().unwrap_or_default())?;
        let from = group.keys.first().and_then(|key| key.as_ref_id());
        all = all.add(to_books(tx, left, from, company)?)?;
    }
    Ok(all)
}

fn to_books(tx: &mut Tx, amount: Dec, from: Option<i64>, company: i64) -> Res<Dec> {
    let own = tx.link("res.company", company, "currency_id")?;
    match (from, own) {
        (Some(from), Some(own)) if from != own => {
            let today = tx.today();
            currency::convert(tx, amount, from, own, today)
        }
        _ => Ok(amount),
    }
}

/// What an order comes to with its taxes, in the currency of its company and at the rate of today.
pub fn total(tx: &mut Tx, order: i64) -> Res<Dec> {
    tx.sudo(|tx| {
        let total = tx.dec(MODEL, order, "total")?;
        let from = tx.link(MODEL, order, "currency_id")?;
        match tx.link(MODEL, order, "company_id")? {
            Some(company) => to_books(tx, total, from, company),
            None => Ok(total),
        }
    })
}

/// Whether the customer would owe more than they may once this quotation is an order.
pub fn would_exceed(tx: &mut Tx, order: i64) -> Res<bool> {
    tx.sudo(|tx| {
        let customer = tx.link(MODEL, order, "commercial_id")?;
        let company = tx.link(MODEL, order, "company_id")?;
        let (Some(customer), Some(company)) = (customer, company) else {
            return Ok(false);
        };
        if !tx.flag(partner::MODEL, customer, LIMITED)? {
            return Ok(false);
        }
        let limit = tx.dec(partner::MODEL, customer, LIMIT)?;
        // Without a rate nobody can tell, and then somebody has to look at it.
        let all = match total(tx, order).and_then(|own| used(tx, customer, company)?.add(own)) {
            Ok(all) => all,
            Err(Error::Invalid(_)) => return Ok(true),
            Err(error) => return Err(error),
        };
        Ok(all > limit)
    })
}

/// So that the history says that somebody has confirmed it all the same.
pub(crate) fn note(tx: &mut Tx, order: i64) -> Res<()> {
    tx.post(MODEL, order, "여신 한도를 넘는 주문을 확정했습니다.")?;
    Ok(())
}

pub(crate) fn screens(s: &mut Screens) {
    let of_company = || partner::may_buy().and(field("parent_id").is_empty());
    s.change_form(partner::MODEL, |form| {
        form.change_section("terms", |terms| {
            terms
                .item(Item::new(LIMITED).when(of_company()))
                .item(Item::new(LIMIT).when(of_company().and(field(LIMITED).eq(true))))
                .item(Item::new("credit_used").when(of_company().and(field(LIMITED).eq(true))))
        })
    });
    s.change_form(order::MODEL, |form| {
        form.warning(
            Tone::Warn,
            "확정하면 이 고객의 여신 한도를 넘습니다.",
            field(OVER).eq(true),
        )
    });
}

//! A company that has goods when this module is switched on gets one entry for all that has happened to them so far.

use crate::entries::{OWN, PRODUCT, Unknown, amounts};
use crate::side;
use app_account::category::{Purpose, account_for};
use app_account::{account, entry, settings};
use app_base::product;
use app_stock::value::MODEL;
use mbase::{Date, Dec, Error, Res};
use mkernel::*;
use std::collections::BTreeMap;

/// Runs at every start. As soon as everything is booked, it finds nothing to do.
pub(crate) fn seed(tx: &mut Tx) -> Res<()> {
    let missing = field("entry_id")
        .is_empty()
        .and(field("amount").ne(0).or(field("correction").ne(0)));
    let mut companies = Vec::new();
    for group in tx.group(MODEL, missing.clone(), &["company_id"], &[])? {
        companies.extend(group.keys.first().and_then(|key| key.as_ref_id()));
    }
    for company in companies {
        let own = missing.clone().and(field("company_id").eq(company));
        tx.in_company(Some(company), |tx| {
            let rows = tx.page(MODEL, &Query::new(own).order("id"))?;
            tx.together(|tx| open(tx, company, &rows))
        })?;
    }
    Ok(())
}

/// The accounts get what they would have got from single entries, but the costs of earlier years are not those of this
/// one any more.
fn open(tx: &mut Tx, company: i64, rows: &[i64]) -> Res<()> {
    let today = tx.today();
    let date = settings::open_day(tx, company, today)?;
    let year = settings::fiscal_start(tx, company, date)?;
    let mut goods: BTreeMap<(i64, i64), Dec> = BTreeMap::new();
    let mut others: BTreeMap<i64, Dec> = BTreeMap::new();
    for row in rows {
        let Some(product) = tx.link(MODEL, *row, "product_id")? else {
            continue;
        };
        let stock = account_for(tx, product, Purpose::Stock)?;
        for (account, amount) in amounts(tx, *row, Unknown::CostOfSales)? {
            let sum = if account == stock {
                goods.entry((account, product)).or_default()
            } else {
                let account = booked_on(tx, account, *row, year)?;
                others.entry(account).or_default()
            };
            *sum = sum.add(amount)?;
        }
    }
    let mut lines = Vec::new();
    for ((account, product), amount) in goods {
        if !amount.is_zero() {
            let name = tx.text(product::MODEL, product, "full_name")?;
            let name = format!("기초 재고: {name}");
            lines.push(side(account, amount, &name)?.set(PRODUCT, product));
        }
    }
    for (account, amount) in others {
        if !amount.is_zero() {
            lines.push(side(account, amount, "기초 재고")?);
        }
    }
    if lines.is_empty() {
        return Ok(());
    }
    let vals = vals! {
        "company_id" => company,
        "date" => date,
        "origin" => "기초 재고",
        OWN => true,
        "is_automatic" => true,
    };
    let entry = entry::create_posted(tx, vals, lines)?;
    tx.write(MODEL, rows, vals! { "entry_id" => entry })
}

/// The account itself, or for costs before this year what is carried over from earlier ones.
fn booked_on(tx: &mut Tx, account: i64, row: i64, year: Date) -> Res<i64> {
    let group = tx.text(account::MODEL, account, "group")?;
    let is_result = matches!(group.as_str(), "income" | "expense");
    let is_old = tx.date(MODEL, row, "date")?.is_some_and(|date| date < year);
    if !is_result || !is_old {
        return Ok(account);
    }
    let retained = tx.find(account::MODEL, field("type").eq("retained"))?;
    retained.ok_or_else(|| {
        Error::Invalid("이월이익잉여금 계정이 없습니다. 계정과목에서 먼저 만드십시오.".to_string())
    })
}

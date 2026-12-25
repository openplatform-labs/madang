//! When a product moves to a category with another stock account, or a category gets another one, what is in stock moves
//! along in the books.

use crate::entries::{OWN, PRODUCT};
use crate::side;
use app_account::category::{Purpose, account_for};
use app_account::entry::{self, LINE};
use app_account::settings;
use app_base::product;
use app_stock::value;
use mbase::{Dec, Res};
use mkernel::*;
use std::collections::BTreeMap;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(product::TEMPLATE)
        .on_change(&["category_id"], products_moved)
        .done()?;
    b.extend(product::CATEGORY)
        .field(
            "stock_worth",
            money("재고 금액", "worth_currency_id")
                .compute(worth, &["parent_id"])
                .reads(&[value::MODEL])
                .groups(&[app_account::READER, app_stock::MANAGER]),
        )
        .field(
            "worth_currency_id",
            many2one("회사 통화", app_base::currency::MODEL).compute(worth_currency, &["name"]),
        )
        .on_change(&["stock_id", "parent_id"], categories_moved)
        .done()
}

/// What the ledger says about the stock of a product, by account. It is the sum of `stock.value`.
pub fn balances(tx: &mut Tx, product: i64, company: i64) -> Res<BTreeMap<i64, Dec>> {
    tx.sudo(|tx| {
        let own = field(PRODUCT)
            .eq(product)
            .and(field("company_id").eq(company))
            .and(field("state").eq("posted"));
        let mut found = BTreeMap::new();
        for group in tx.group(LINE, own, &["account_id"], &["balance"])? {
            let account = group.keys.first().and_then(|key| key.as_ref_id());
            if let (Some(account), Some(sum)) = (account, group.sums.first())
                && !sum.is_zero()
            {
                found.insert(account, *sum);
            }
        }
        Ok(found)
    })
}

fn products_moved(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let own = field("template_id").is_in(ids.to_vec());
    move_all(tx, own)
}

fn categories_moved(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        move_all(tx, field("template_id.category_id").child_of(*id))?;
    }
    Ok(())
}

/// Books what these products are worth on the accounts that they have now.
fn move_all(tx: &mut Tx, products: Domain) -> Res<()> {
    let products = tx.page(product::MODEL, &Query::new(products).archived())?;
    if products.is_empty() {
        return Ok(());
    }
    let valued = field("product_id").is_in(products);
    let mut companies: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    for group in tx.group(value::MODEL, valued, &["company_id", "product_id"], &[])? {
        let mut keys = group.keys.iter().map(|key| key.as_ref_id());
        if let (Some(Some(company)), Some(Some(product))) = (keys.next(), keys.next()) {
            companies.entry(company).or_default().push(product);
        }
    }
    for (company, products) in companies {
        tx.in_company(Some(company), |tx| move_in(tx, company, &products))?;
    }
    Ok(())
}

fn move_in(tx: &mut Tx, company: i64, products: &[i64]) -> Res<()> {
    let mut lines = Vec::new();
    for product in products {
        let booked = balances(tx, *product, company)?;
        if booked.is_empty() {
            continue;
        }
        let now = account_for(tx, *product, Purpose::Stock)?;
        let name = tx.text(product::MODEL, *product, "full_name")?;
        let name = format!("재고 계정 변경: {name}");
        for (account, amount) in booked {
            if account != now {
                lines.push(side(now, amount, &name)?.set(PRODUCT, *product));
                lines.push(side(account, amount.neg()?, &name)?.set(PRODUCT, *product));
            }
        }
    }
    if lines.is_empty() {
        return Ok(());
    }
    let today = tx.today();
    let vals = vals! {
        "company_id" => company,
        "date" => settings::open_day(tx, company, today)?,
        "origin" => "재고 계정 변경",
        OWN => true,
        "is_automatic" => true,
    };
    entry::create_posted(tx, vals, lines)?;
    Ok(())
}

/// With what lies in the categories below, for the company that the user works in.
fn worth(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let company = tx.company();
    for id in ids {
        let own = field("company_id")
            .eq(company)
            .and(field("category_id").child_of(*id));
        let found = tx.group(value::MODEL, own, &[], &["total"])?;
        let sum = found.first().and_then(|group| group.sums.first().copied());
        tx.assign(
            product::CATEGORY,
            *id,
            "stock_worth",
            sum.unwrap_or(Dec::ZERO),
        )?;
    }
    Ok(())
}

fn worth_currency(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let own = app_base::currency::of_company(tx)?;
    for id in ids {
        tx.assign(product::CATEGORY, *id, "worth_currency_id", own)?;
    }
    Ok(())
}

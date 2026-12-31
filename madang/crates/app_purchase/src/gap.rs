//! The difference between what goods were worth when they came and what the vendor bills for them.
//!
//! Goods that are received stand on the clearing account at the price of the order, and the bill takes them off it at
//! its own price. For as much of a line as has come and is billed, an entry moves the difference to the account for
//! price differences. It is computed anew from all receipts and bills of the line whenever one of them changes, so it
//! doesn't matter what comes first, and nothing is left when everything has come and is billed.

use crate::{bill, line, must, order, work};
use app_account::category::{self, Purpose};
use app_account::entry::{self, Kind, LINE};
use app_account::{account, settings};
use app_base::{currency, product};
use app_stock::value;
use mbase::{Date, Dec, Res, Round};
use mkernel::*;
use std::collections::{BTreeMap, BTreeSet};

/// On the line of an entry that cleared a difference: the line of the order.
const LINK: &str = "gap_line_id";
/// On the other line of such an entry, which has the difference itself. It is a field of its own, since the sum of what
/// is cleared must not count it.
pub const COST: &str = "gap_cost_line_id";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.extend(LINE)
        .field(
            LINK,
            many2one("차이를 정리한 발주 품목", line::MODEL)
                .on_delete_restrict()
                .readonly()
                .no_copy(),
        )
        .field(
            COST,
            many2one("차이가 난 발주 품목", line::MODEL)
                .on_delete_restrict()
                .readonly()
                .no_copy()
                .help("매입 가격 차이의 비용이 어느 발주 품목에서 났는지입니다."),
        )
        // Noted together with the account, since that of a category may change later. For the same reason, `transit_id`
        // is one that a user could edit.
        .field(
            "clears_receipt",
            boolean("입고와 정산")
                .compute(clears, &["account_id", "product_id"])
                .reads(category::READS)
                .stored()
                .editable()
                .readonly(),
        )
        .done()?;
    b.extend(value::MODEL)
        .field(
            "transit_id",
            many2one("미착 정산 계정", account::MODEL)
                .on_delete_restrict()
                .compute(transit, &["kind", "product_id"])
                .reads(category::READS)
                .stored()
                .editable(),
        )
        .on_create(received)
        .done()?;
    b.extend(entry::MODEL)
        .field(
            "gap_bill_id",
            many2one("차이가 난 청구서", entry::MODEL)
                .on_delete_restrict()
                .readonly()
                .no_copy(),
        )
        .on_change(&["state"], bill_moved)
        .before("reverse", keep_own)
        .done()?;
    b.extend(entry::MODEL)
        .field(
            "gap_entry_ids",
            one2many("매입 가격 차이 전표", entry::MODEL, "gap_bill_id"),
        )
        .done()
}

fn clears(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let transit = match tx.link(LINE, *id, "product_id")? {
            Some(product) => category::find_for(tx, product, Purpose::Transit)?,
            None => None,
        };
        let clears = transit.is_some() && transit == tx.link(LINE, *id, "account_id")?;
        tx.assign(LINE, *id, "clears_receipt", clears)?;
    }
    Ok(())
}

/// Stored figures are worked out when somebody asks. For new items of bills that is now, so that the account and what
/// it means agree even if the same piece of work goes on to give the category another account.
pub(crate) fn settle_accounts(tx: &mut Tx, items: &[i64]) -> Res<()> {
    for item in items {
        tx.flag(LINE, *item, "clears_receipt")?;
    }
    Ok(())
}

fn transit(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let product = tx.link(value::MODEL, *id, "product_id")?;
        let transit = match product {
            Some(product) if tx.text(value::MODEL, *id, "kind")? == "supplier" => {
                category::find_for(tx, product, Purpose::Transit)?
            }
            _ => None,
        };
        tx.assign(value::MODEL, *id, "transit_id", transit)?;
    }
    Ok(())
}

fn received(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let mut dates: BTreeMap<(Date, bool), BTreeSet<i64>> = BTreeMap::new();
    for id in ids {
        if tx.text(value::MODEL, *id, "kind")? != "supplier" {
            continue;
        }
        let Some(line) = tx.link(value::MODEL, *id, "move_id.purchase_line_id")? else {
            continue;
        };
        let date = tx.date(value::MODEL, *id, "date")?.unwrap_or(tx.today());
        let went_back = tx
            .link(value::MODEL, *id, "move_id.return_of_id")?
            .is_some();
        dates.entry((date, went_back)).or_default().insert(line);
    }
    for ((date, went_back), lines) in dates {
        settle(tx, &lines, date, vals! { "takes_back" => went_back })?;
    }
    Ok(())
}

/// A bill was posted, or it was taken back.
fn bill_moved(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_posted = tx.text(entry::MODEL, *id, "state")? == "posted";
        let kind = Kind::of(tx, *id)?;
        if !matches!(kind, Kind::PurchaseBill | Kind::PurchaseRefund) {
            if !is_posted {
                refuse_own(tx, *id)?;
            }
            continue;
        }
        let mut lines = BTreeSet::new();
        for item in tx.links(entry::MODEL, *id, "item_ids")? {
            lines.extend(tx.link(LINE, item, bill::LINK)?);
        }
        let date = tx.date(entry::MODEL, *id, "date")?.unwrap_or(tx.today());
        let takes_back = kind.is_refund() || !is_posted;
        let vals = vals! { "gap_bill_id" => *id, "takes_back" => takes_back };
        settle(tx, &lines, date, vals)?;
    }
    Ok(())
}

fn keep_own(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        refuse_own(tx, *id)?;
    }
    Ok(())
}

fn refuse_own(tx: &mut Tx, entry: i64) -> Res<()> {
    let own = field("move_id").eq(entry).and(field(LINK).is_set());
    if tx.count(LINE, own)? > 0 {
        return Err(crate::refuse(
            "청구서와 입고에서 저절로 생긴 전표입니다. 청구서를 고치면 따라서 정리됩니다.",
        ));
    }
    Ok(())
}

/// What one side says of a line of an order: the quantity in the unit of the product, and the amounts in the currency
/// of the company on each clearing account.
#[derive(Default)]
struct Side {
    quantity: Option<Dec>,
    amounts: BTreeMap<i64, Dec>,
}

impl Side {
    fn quantity(&self) -> Dec {
        self.quantity.unwrap_or(Dec::ZERO)
    }

    fn add(&mut self, quantity: Dec, account: Option<i64>, amount: Dec) -> Res<()> {
        self.quantity = Some(self.quantity().add(quantity)?);
        if let Some(account) = account {
            let sum = self.amounts.entry(account).or_insert(Dec::ZERO);
            *sum = sum.add(amount)?;
        }
        Ok(())
    }

    /// The part of the amount that belongs to so much of the quantity.
    fn share(&self, account: i64, quantity: Dec, step: Dec) -> Res<Dec> {
        let amount = self.amounts.get(&account).copied().unwrap_or(Dec::ZERO);
        let all = self.quantity();
        if all.is_zero() || all == quantity {
            return Ok(amount);
        }
        amount
            .mul_div(quantity, all)?
            .round_step(step, Round::HalfUp)
    }
}

fn came(tx: &mut Tx, line: i64) -> Res<Side> {
    let mut side = Side::default();
    let own = field("move_id.purchase_line_id")
        .eq(line)
        .and(field("kind").eq("supplier"));
    for id in tx.search(value::MODEL, own)? {
        let quantity = tx.dec(value::MODEL, id, "quantity")?;
        let account = tx.link(value::MODEL, id, "transit_id")?;
        let amount = tx.dec(value::MODEL, id, "amount")?;
        side.add(quantity, account, amount)?;
    }
    Ok(side)
}

fn was_billed(tx: &mut Tx, line: i64) -> Res<Side> {
    let mut side = Side::default();
    // Nothing comes of it, and its quantities say nothing.
    if line::is_by_amount(tx, line)? {
        return Ok(side);
    }
    let Some(unit) = tx.link(line::MODEL, line, "product_id.unit_id")? else {
        return Ok(side);
    };
    for item in tx.links(line::MODEL, line, "bill_item_ids")? {
        if tx.text(LINE, item, "state")? != "posted" {
            continue;
        }
        let quantity = line::billed(tx, item, unit)?;
        let account = if tx.flag(LINE, item, "clears_receipt")? {
            tx.link(LINE, item, "account_id")?
        } else {
            None
        };
        let amount = tx.dec(LINE, item, "balance")?;
        side.add(quantity, account, amount)?;
    }
    Ok(side)
}

/// What entries of this module have moved for the line so far.
fn settled(tx: &mut Tx, line: i64) -> Res<BTreeMap<i64, Dec>> {
    let mut sums = BTreeMap::new();
    let own = field(LINK).eq(line).and(field("state").eq("posted"));
    for id in tx.search(LINE, own)? {
        if let Some(account) = tx.link(LINE, id, "account_id")? {
            let sum = sums.entry(account).or_insert(Dec::ZERO);
            *sum = sum.add(tx.dec(LINE, id, "balance")?)?;
        }
    }
    Ok(sums)
}

/// What is to be moved for one line now, by clearing account. Above zero, it is a debit there.
fn missing(tx: &mut Tx, line: i64, step: Dec) -> Res<Vec<(i64, Dec)>> {
    let came = came(tx, line)?;
    let billed = was_billed(tx, line)?;
    let settled = settled(tx, line)?;
    let both = came.quantity().min(billed.quantity()).max(Dec::ZERO);
    let both = if came.quantity() == billed.quantity() {
        came.quantity()
    } else {
        both
    };
    let mut accounts = BTreeSet::new();
    accounts.extend(came.amounts.keys().copied());
    accounts.extend(billed.amounts.keys().copied());
    accounts.extend(settled.keys().copied());
    let mut found = Vec::new();
    for account in accounts {
        let wanted = came
            .share(account, both, step)?
            .sub(billed.share(account, both, step)?)?;
        let done = settled.get(&account).copied().unwrap_or(Dec::ZERO);
        let missing = wanted.sub(done)?;
        if !missing.is_zero() {
            found.push((account, missing));
        }
    }
    Ok(found)
}

/// Brings what is settled for these lines of orders to what their receipts and bills say. `why` are the fields of the
/// entry that say what it follows from.
fn settle(tx: &mut Tx, lines: &BTreeSet<i64>, date: Date, why: Vals) -> Res<()> {
    let mut companies: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    for line in lines {
        let company = must(tx.link(line::MODEL, *line, "company_id")?, "회사")?;
        companies.entry(company).or_default().push(*line);
    }
    for (company, lines) in companies {
        work(tx, |tx| {
            tx.in_company(Some(company), |tx| {
                book(tx, company, &lines, date, why.clone())
            })
        })?;
    }
    Ok(())
}

fn book(tx: &mut Tx, company: i64, lines: &[i64], date: Date, why: Vals) -> Res<()> {
    let own = currency::of_company(tx)?;
    let step = currency::step(tx, own)?;
    let mut entries = Vec::new();
    let mut names = Vec::new();
    let mut vendor = None;
    for line in lines {
        let missing = missing(tx, *line, step)?;
        if missing.is_empty() {
            continue;
        }
        let product = must(tx.link(line::MODEL, *line, "product_id")?, "상품")?;
        let gap = category::account_for(tx, product, Purpose::PriceGap)?;
        let name = tx.text(product::MODEL, product, "full_name")?;
        let name = format!("매입 가격 차이: {name}");
        let order = must(tx.link(line::MODEL, *line, "order_id")?, "발주")?;
        vendor = tx.link(order::MODEL, order, "partner_id")?;
        for (account, amount) in missing {
            let own = side(account, amount, &name)?.set(LINK, *line);
            entries.push(own.set("partner_id", vendor));
            let other = side(gap, amount.neg()?, &name)?.set(COST, *line);
            entries.push(other.set("partner_id", vendor));
        }
        names.push(tx.text(order::MODEL, order, "name")?);
    }
    if entries.is_empty() {
        return Ok(());
    }
    names.dedup();
    let date = settings::open_day(tx, company, date)?;
    let vals = why
        .set("company_id", company)
        .set("date", date)
        .set("partner_id", vendor)
        .set("origin", names.join(", "))
        .set("is_automatic", true);
    entry::create_posted(tx, vals, entries)?;
    Ok(())
}

/// A debit, or below zero a credit.
fn side(account: i64, amount: Dec, name: &str) -> Res<Vals> {
    let (kind, size) = if amount.is_negative() {
        ("credit", amount.neg()?)
    } else {
        ("debit", amount)
    };
    Ok(vals! { "account_id" => account, kind => size, "name" => name })
}

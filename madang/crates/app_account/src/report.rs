//! The reports. All of them are sums of posted lines of the ledger, for the company that the user works in, so they
//! agree with each other. Every row opens the lines behind it.

mod ageing;
mod balance_sheet;
pub mod income;
mod ledger;
mod partners;
mod periods;
mod trial;
mod vat;

pub use periods::spans;

use crate::entry::{self, LINE};
use crate::{READER, REPORTS, account, refuse, settings, this_day};
use app_base::currency;
use mbase::{Date, Dec, Res};
use mkernel::*;
use mui::*;
use std::collections::BTreeMap;

/// The order here is the order in the rail.
pub(crate) fn screens(s: &mut Screens) {
    ageing::screens(s);
    income::screens(s);
    balance_sheet::screens(s);
    trial::screens(s);
    vat::screens(s);
    ledger::screens(s);
    partners::screens(s);
}

fn view(key: &str, title: &str, run: fn(&mut Tx, &Vals) -> Res<Report>) -> ReportView {
    ReportView::new(key, title, run)
        .stage(REPORTS)
        .groups(&[READER])
}

/// Whose books the report is about.
#[derive(Debug, Clone, Copy)]
struct Books {
    company: i64,
    currency: i64,
}

impl Books {
    fn of(tx: &mut Tx) -> Res<Books> {
        let company = tx
            .company()
            .ok_or_else(|| refuse("회사를 골라 주십시오."))?;
        let currency = currency::of_company(tx)?;
        Ok(Books { company, currency })
    }

    fn posted(&self) -> Domain {
        field("state")
            .eq("posted")
            .and(field("company_id").eq(self.company))
    }

    fn money(&self, amount: Dec) -> ReportCell {
        ReportCell::Money(amount, self.currency)
    }

    /// The cells of a row with a name and amounts.
    fn row(&self, name: &str, amounts: &[Dec]) -> Vec<ReportCell> {
        let mut cells = vec![text(name)];
        cells.extend(amounts.iter().map(|amount| self.money_if_any(*amount)));
        cells
    }

    /// An empty cell instead of a zero, where zeros would hide the figures.
    fn money_if_any(&self, amount: Dec) -> ReportCell {
        if amount.is_zero() {
            ReportCell::Blank
        } else {
            self.money(amount)
        }
    }
}

fn lines(domain: Domain, title: &str) -> Outcome {
    Outcome::OpenList {
        model: LINE.to_string(),
        domain,
        title: title.to_string(),
    }
}

/// Debit and credit of the lines, by the record that they have in the field.
fn sums(tx: &mut Tx, domain: Domain, by: &str) -> Res<BTreeMap<Option<i64>, (Dec, Dec)>> {
    let mut found = BTreeMap::new();
    for group in tx.group(LINE, domain, &[by], &["debit", "credit"])? {
        let key = group.keys.first().and_then(|key| key.as_ref_id());
        if let [debit, credit] = group.sums.as_slice() {
            found.insert(key, (*debit, *credit));
        }
    }
    Ok(found)
}

/// Debit less credit, by account.
fn balances(tx: &mut Tx, domain: Domain) -> Res<BTreeMap<i64, Dec>> {
    let mut found = BTreeMap::new();
    for (account, (debit, credit)) in sums(tx, domain, "account_id")? {
        if let Some(account) = account {
            found.insert(account, debit.sub(credit)?);
        }
    }
    Ok(found)
}

/// Debit less credit by the first day of the month and by account. The years of the books and the pieces of a period
/// begin with a month, so going through the lines once is enough for all of them.
struct Months(BTreeMap<(Date, i64), Dec>);

impl Months {
    fn of(tx: &mut Tx, domain: Domain) -> Res<Months> {
        let mut found = BTreeMap::new();
        let by = ["date:month", "account_id"];
        for group in tx.group(LINE, domain, &by, &["debit", "credit"])? {
            if let ([Value::Date(month), Value::Ref(account)], [debit, credit]) =
                (group.keys.as_slice(), group.sums.as_slice())
            {
                found.insert((*month, *account), debit.sub(*credit)?);
            }
        }
        Ok(Months(found))
    }

    /// By account, over the months that are wanted.
    fn sum<F: Fn(Date) -> bool>(&self, is_wanted: F) -> Res<BTreeMap<i64, Dec>> {
        let mut found = BTreeMap::new();
        for ((month, account), balance) in &self.0 {
            if is_wanted(*month) {
                let sum = found.entry(*account).or_insert(Dec::ZERO);
                *sum = sum.add(*balance)?;
            }
        }
        Ok(found)
    }
}

struct Account {
    id: i64,
    label: String,
    kind: String,
    group: String,
}

impl Account {
    /// Whether it starts each year from zero.
    fn is_result(&self) -> bool {
        matches!(self.group.as_str(), "income" | "expense")
    }

    /// Whether it grows with a credit.
    fn is_credit(&self) -> bool {
        matches!(self.group.as_str(), "liability" | "equity" | "income")
    }
}

/// All accounts by their codes, also those that aren't used any more.
fn accounts(tx: &mut Tx) -> Res<Vec<Account>> {
    let mut found = Vec::new();
    for id in tx.page(account::MODEL, &Query::new(Domain::All).archived())? {
        found.push(Account {
            id,
            label: tx.text(account::MODEL, id, "label")?,
            kind: tx.text(account::MODEL, id, "type")?,
            group: tx.text(account::MODEL, id, "group")?,
        });
    }
    Ok(found)
}

/// A condition for the accounts that count for one year only.
fn is_result() -> Domain {
    field("account_id.group").is_in(["income", "expense"])
}

fn date_of(params: &Vals, name: &str) -> Option<Date> {
    match params.value(name) {
        Value::Date(date) => Some(date),
        _ => None,
    }
}

fn this_year(tx: &mut Tx) -> Res<Input> {
    let today = tx.today();
    match tx.company() {
        Some(company) => Ok(settings::fiscal_start(tx, company, today)?.into()),
        None => Ok(today.into()),
    }
}

/// The days from and until which a report counts.
fn period(tx: &mut Tx, params: &Vals) -> Res<(Date, Date)> {
    let until = date_of(params, "until").unwrap_or(tx.today());
    let since = date_of(params, "since");
    let since = since.ok_or_else(|| refuse("'시작일'을 적어 주십시오."))?;
    if since > until {
        return Err(refuse("'시작일'은 종료일보다 늦을 수 없습니다."));
    }
    Ok((since, until))
}

/// The first day of a period, at first that of this year of the books.
pub fn since_param() -> Param {
    Param::date("since", "시작일")
        .required()
        .default_with(this_year)
}

/// Up to the end of the year, so that an entry of a coming day isn't missing.
pub fn until_param() -> Param {
    Param::date("until", "종료일")
        .required()
        .default_with(periods::year_end)
}

/// Column by column.
fn add(sums: &mut [Dec], amounts: &[Dec]) -> Res<()> {
    for (sum, amount) in sums.iter_mut().zip(amounts) {
        *sum = sum.add(*amount)?;
    }
    Ok(())
}

fn text(words: &str) -> ReportCell {
    ReportCell::Text(words.to_string())
}

/// Before the accounts that belong to the row above. A browser keeps this wide space.
const INDENT: &str = "\u{2003}";

/// A report shows 1,000 rows at most.
const MOST: usize = 990;

/// The partners for whom there is no room, as one row, so that the rows still add up to the totals.
fn others_row(report: &mut Report, books: Books, count: usize, amounts: &[Dec]) {
    let others = count.saturating_sub(MOST);
    if others > 0 {
        let name = format!("그 밖의 거래처 {others}곳");
        report.row(ReportRow::new(books.row(&name, amounts)).tone(Tone::Info));
        report.note = "거래처가 많아 나머지는 마지막 줄에 모았습니다.".to_string();
    }
}

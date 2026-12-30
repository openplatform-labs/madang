use app_account::entry::{self, Kind, LINE, MODEL as MOVE};
use app_account::{account, invoice, matching, payment};
use mbase::{Clock, Date, DateTime, Dec, Error, Res};
use mkernel::*;
use mui::{Module, Report, Views, declare};

/// 2026-12-24 09:00 in Korea.
const NOW: i64 = 1_798_070_400;

pub const MODULES: &[Module] = &[app_base::MODULE, app_account::MODULE];

/// The books of a new company.
pub fn books() -> Res<Db> {
    with(|_| Ok(()))
}

/// The same with a module of the test on top.
pub fn with(module: fn(&mut Builder) -> Res<()>) -> Res<Db> {
    let mut builder = Builder::new();
    for known in MODULES {
        (known.models)(&mut builder)?;
    }
    module(&mut builder)?;
    Db::for_tests(builder.build()?, Clock::fixed(DateTime::from_secs(NOW)?))
}

/// The program without a browser: its data and its reports.
pub struct Office {
    pub db: Db,
    pub views: Views,
}

impl Office {
    pub fn new() -> Res<Office> {
        let (registry, views) = declare(MODULES)?;
        let clock = Clock::fixed(DateTime::from_secs(NOW)?);
        let db = Db::for_tests(registry, clock)?;
        Ok(Office {
            db,
            views: views.office,
        })
    }

    /// With the demo of the last eight weeks.
    pub fn with_demo() -> Res<Office> {
        let mut office = Office::new()?;
        office.run(app_account::demo::load)?;
        Ok(office)
    }

    pub fn run<T, F: FnOnce(&mut Tx) -> Res<T>>(&mut self, work: F) -> Res<T> {
        self.db.run(&Ctx::system(), work)
    }
}

pub fn report(tx: &mut Tx, views: &Views, key: &str, params: Vals) -> Res<Report> {
    (views.report(key)?.run)(tx, &params)
}

/// Runs as the program and checks that everything computed is right afterwards.
pub fn run<T>(work: fn(&mut Tx) -> Res<T>) -> Res<T> {
    let mut db = books()?;
    let made = db.run(&Ctx::system(), work)?;
    db.audit()?;
    Ok(made)
}

pub fn dec(text: &str) -> Dec {
    Dec::parse(text).unwrap()
}

pub fn day(text: &str) -> Date {
    Date::parse(text).unwrap()
}

/// The words of an error that the user gets to see.
pub fn refusal<T: std::fmt::Debug>(result: Res<T>) -> String {
    match result {
        Err(Error::Invalid(text)) => text,
        other => format!("not refused: {other:?}"),
    }
}

pub fn partner(tx: &mut Tx, name: &str) -> Res<i64> {
    tx.create("res.partner", vals! { "name" => name, "type" => "company" })
}

/// The seeded account with this code.
pub fn account(tx: &mut Tx, code: &str) -> Res<i64> {
    tx.xid(&format!("account.account/{code}"))
}

pub fn tax(tx: &mut Tx, key: &str) -> Res<i64> {
    tx.xid(&format!("account.tax/{key}"))
}

pub fn journal(tx: &mut Tx, code: &str) -> Res<i64> {
    let found = tx.find("account.journal", field("code").eq(code))?;
    Ok(found.unwrap())
}

pub fn currency(tx: &mut Tx, code: &str) -> Res<i64> {
    tx.xid(&format!("base.currency/{code}"))
}

/// So many units of the currency cost this many won from this day on.
pub fn rate(tx: &mut Tx, code: &str, date: &str, value: &str) -> Res<i64> {
    let vals = vals! {
        "currency_id" => currency(tx, code)?,
        "date" => day(date),
        "value" => dec(value),
    };
    tx.create("res.currency.rate", vals)
}

/// An item without a product.
pub fn item(name: &str, quantity: &str, price: &str) -> Vals {
    vals! { "name" => name, "quantity" => dec(quantity), "unit_price" => dec(price) }
}

/// A draft from this day.
pub fn draft(tx: &mut Tx, kind: Kind, partner: i64, date: &str, items: Vec<Vals>) -> Res<i64> {
    let vals = vals! { "partner_id" => partner, "invoice_date" => day(date) };
    invoice::create(tx, kind, vals, items)
}

/// The same, posted, with one item.
pub fn posted(tx: &mut Tx, kind: Kind, partner: i64, date: &str, price: &str) -> Res<i64> {
    let made = draft(tx, kind, partner, date, vec![item("물건", "1", price)])?;
    entry::post(tx, &[made])?;
    Ok(made)
}

/// The ledger of an entry: code of the account, debit, credit.
pub fn ledger(tx: &mut Tx, id: i64) -> Res<Vec<(String, String, String)>> {
    let mut found = Vec::new();
    for line in tx.links(MOVE, id, "line_ids")? {
        found.push((
            tx.text(LINE, line, "account_id.code")?,
            tx.dec(LINE, line, "debit")?.to_string(),
            tx.dec(LINE, line, "credit")?.to_string(),
        ));
    }
    Ok(found)
}

pub fn lines(rows: &[(&str, &str, &str)]) -> Vec<(String, String, String)> {
    let row = |(code, debit, credit): &(&str, &str, &str)| {
        (code.to_string(), debit.to_string(), credit.to_string())
    };
    rows.iter().map(row).collect()
}

/// Posts a payment that settles these documents, the earliest due first.
pub fn pay(tx: &mut Tx, documents: &[i64], args: Vals) -> Res<i64> {
    tx.run_action(MOVE, "pay", documents, &args)?;
    let last = tx.page(
        payment::MODEL,
        &Query::new(Domain::All).order("id desc").page(0, 1),
    )?;
    Ok(last.first().copied().unwrap())
}

/// The first line of the entry on an account of this type.
pub fn line_on(tx: &mut Tx, id: i64, kind: &str) -> Res<i64> {
    let wanted = field("move_id").eq(id).and(field("account_type").eq(kind));
    Ok(tx.find(LINE, wanted)?.unwrap())
}

pub fn receivable(tx: &mut Tx, id: i64) -> Res<i64> {
    line_on(tx, id, account::RECEIVABLE)
}

/// Number, state, what is open and how it is paid.
pub fn standing(tx: &mut Tx, id: i64) -> Res<(String, String, String, String)> {
    Ok((
        tx.text(MOVE, id, "name")?,
        tx.text(MOVE, id, "state")?,
        tx.dec(MOVE, id, "residual")?.to_string(),
        tx.text(MOVE, id, "payment_state")?,
    ))
}

pub fn matches(tx: &mut Tx) -> Res<Vec<i64>> {
    tx.page(matching::MODEL, &Query::new(Domain::All).order("id"))
}

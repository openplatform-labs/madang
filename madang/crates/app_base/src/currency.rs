//! Currencies, and what they are worth in the currency of a company.

mod rate;
mod screens;
mod seed;

pub use rate::{Rate, convert, convert_all, rate, relative};
pub(crate) use screens::{admin, screens};

use crate::{SYSTEM, USER, refuse};
use mbase::{Dec, Res};
use mkernel::*;

pub const MODEL: &str = "res.currency";
/// Whoever keeps the books notes them, so that module grants the right.
pub const RATES: &str = "res.currency.rate";

/// For `Field::reads` of a computation that converts amounts.
pub const READS: &[&str] = &[MODEL, RATES, "res.company"];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "통화")
        .field(
            "name",
            text("코드")
                .required()
                .indexed()
                .help("KRW, USD처럼 영문 대문자 세 글자입니다."),
        )
        .field("full_name", text("이름"))
        .field("symbol", text("기호"))
        .field(
            "rounding",
            decimal("반올림 단위")
                .default(Dec::parse("0.01")?)
                .help("원은 1, 달러는 0.01입니다."),
        )
        .field(
            "quote_units",
            integer("고시 단위")
                .default(1)
                .help("환율을 몇 단위의 값으로 적는지입니다. 엔은 100입니다."),
        )
        .field("active", boolean("사용").default(true))
        .field("rate_ids", one2many("환율", RATES, "currency_id"))
        .field(
            "rate_text",
            text("최근 환율").compute(
                rate_text,
                &["name", "rate_ids.date", "rate_ids.units", "rate_ids.value"],
            ),
        )
        .order("name")
        .search_by(&["name", "full_name"])
        .unique(&["name"], "'코드'가 같은 통화가 이미 있습니다.")
        .constraint(&["name", "rounding", "quote_units"], check_currency)
        .on_create(tidy_code)
        .on_change(&["name"], tidy_code)
        .permit(USER, "r", Domain::All)
        .permit(SYSTEM, "crud", Domain::All)
        .done()?;
    rate::register(b)?;
    b.seed(seed::seed);
    Ok(())
}

/// The currency that the company keeps its books in.
pub fn of_company(tx: &mut Tx) -> Res<i64> {
    let company = tx
        .company()
        .ok_or_else(|| refuse("일하는 회사를 먼저 정해 주십시오."))?;
    let currency = tx.sudo(|tx| tx.link("res.company", company, "currency_id"))?;
    currency.ok_or_else(|| refuse("회사의 통화를 먼저 정해 주십시오."))
}

/// The smallest amount in this currency, as `mcalc` wants it.
pub fn step(tx: &mut Tx, currency: i64) -> Res<Dec> {
    tx.sudo(|tx| tx.dec(MODEL, currency, "rounding"))
}

/// For the default of a currency field. Empty as long as the company has none.
pub fn default_currency(tx: &mut Tx) -> Res<Value> {
    let Some(company) = tx.company() else {
        return Ok(Value::Null);
    };
    let currency = tx.sudo(|tx| tx.link("res.company", company, "currency_id"))?;
    Ok(Value::from(currency))
}

fn tidy_code(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let typed = tx.text(MODEL, *id, "name")?;
        let code = typed.trim().to_ascii_uppercase();
        if code != typed {
            tx.set(MODEL, *id, "name", code)?;
        }
    }
    Ok(())
}

fn check_currency(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let code = tx.text(MODEL, *id, "name")?;
        if code.len() != 3 || !code.chars().all(|letter| letter.is_ascii_uppercase()) {
            return Err(refuse("'코드'는 영문 세 글자입니다."));
        }
        if !tx.dec(MODEL, *id, "rounding")?.is_positive() {
            return Err(refuse("'반올림 단위'는 0보다 커야 합니다."));
        }
        if tx.int(MODEL, *id, "quote_units")? < 1 {
            return Err(refuse("'고시 단위'는 1 이상이어야 합니다."));
        }
    }
    Ok(())
}

fn rate_text(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let Some(company) = tx.company() else {
        return Ok(());
    };
    let own = of_company(tx)?;
    let own = tx.sudo(|tx| tx.text(MODEL, own, "name"))?;
    for id in ids {
        let known = field("currency_id")
            .eq(*id)
            .and(field("company_id").eq(company))
            .and(field("date").le(tx.today()));
        let Some(rate) = tx.find(RATES, known)? else {
            continue;
        };
        let units = tx.int(RATES, rate, "units")?;
        let value = tx.dec(RATES, rate, "value")?;
        let date = tx.date(RATES, rate, "date")?;
        let date = date.map_or(String::new(), |date| format!(" ({date})"));
        let name = tx.text(MODEL, *id, "name")?;
        let value = value.grouped(mcalc::money::digits(value));
        let text = format!("{units} {name} = {value} {own}{date}");
        tx.assign(MODEL, *id, "rate_text", text)?;
    }
    Ok(())
}

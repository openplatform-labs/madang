//! A rate says what a number of units cost in the currency of the company: 1 USD = 1,380, 100 JPY = 920.55. That is how
//! banks publish them, and it keeps the digits that 0.000725 dollars for a won would lose.

use super::{MODEL, RATES, of_company, step};
use crate::{SYSTEM, USER, limit, refuse};
use mbase::{Date, Dec, Error, Res};
use mcalc::money;
use mkernel::*;

/// A new rate that is further away from the last one than this many percent is probably a typing mistake.
const ODD_PERCENT: i32 = 20;

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.model(RATES, "환율")
        .field(
            "currency_id",
            many2one("통화", MODEL).required().on_delete_cascade(),
        )
        .field(
            "date",
            date("날짜")
                .required()
                .default(today())
                .help("이 날짜의 거래부터 적용됩니다."),
        )
        .field(
            "units",
            integer("단위")
                .compute(quote_units, &["currency_id"])
                .reads(&["currency_id.quote_units"])
                .stored()
                .editable(),
        )
        .field(
            "value",
            decimal("환율").help("이 단위만큼을 회사 통화로 바꾼 값입니다."),
        )
        .field(
            "company_id",
            many2one("회사", "res.company")
                .required()
                .default(my_company()),
        )
        .order("date desc, id desc")
        .unique(
            &["currency_id", "company_id", "date"],
            "이 날짜의 환율이 이미 있습니다.",
        )
        .constraint(
            &["currency_id", "company_id.currency_id", "units", "value"],
            check_rate,
        )
        .onchange(&["value", "units"], warn_if_odd)
        .permit(USER, "r", Domain::All)
        .permit(SYSTEM, "crud", Domain::All)
        .restrict("crud", in_my_companies())
        .done()
}

/// `units` of a currency cost `value` in the currency of the company.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rate {
    pub units: Dec,
    pub value: Dec,
    /// The day it was noted. `None` for the currency of the company itself.
    pub date: Option<Date>,
}

/// The last rate noted for `date` or a day before it, or else the earliest one. Without any rate this fails, since one to
/// one would be silently wrong.
pub fn rate(tx: &mut Tx, currency: i64, date: Date) -> Res<Rate> {
    if currency == of_company(tx)? {
        return Ok(Rate {
            units: Dec::ONE,
            value: Dec::ONE,
            date: None,
        });
    }
    tx.sudo(|tx| {
        let known = field("currency_id")
            .eq(currency)
            .and(field("company_id").eq(tx.company()));
        let noted = known.clone().and(field("date").le(date));
        let last = Query::new(noted).order("date desc").page(0, 1);
        let first = Query::new(known).order("date").page(0, 1);
        let mut found = tx.page(RATES, &last)?;
        found.extend(tx.page(RATES, &first)?);
        let Some(id) = found.first().copied() else {
            let name = tx.text(MODEL, currency, "name")?;
            return Err(Error::Invalid(format!(
                "{name} 환율이 없습니다. 기준 정보의 통화에 먼저 적어 주십시오."
            )));
        };
        Ok(Rate {
            units: Dec::from_int(tx.int(RATES, id, "units")?)?,
            value: tx.dec(RATES, id, "value")?,
            date: tx.date(RATES, id, "date")?,
        })
    })
}

/// An amount in another currency, rounded to its smallest amount.
pub fn convert(tx: &mut Tx, amount: Dec, from: i64, to: i64, date: Date) -> Res<Dec> {
    let step = step(tx, to)?;
    let (from, to) = pair(tx, from, to, date)?;
    money::convert(amount, from, to, step)
}

/// Amounts that belong together, such as the lines of a document. They add up to their converted sum. Credits are
/// negative.
pub fn convert_all(tx: &mut Tx, amounts: &[Dec], from: i64, to: i64, date: Date) -> Res<Vec<Dec>> {
    let step = step(tx, to)?;
    let (from, to) = pair(tx, from, to, date)?;
    money::convert_all(amounts, from, to, step)
}

/// How much of the currency `scale` units of the company's currency buy, as `mcalc::price` and `mcalc::vendor` want it. With
/// a won and a scale of 1 only three digits would be left.
pub fn relative(tx: &mut Tx, currency: i64, date: Date, scale: Dec) -> Res<Dec> {
    let rate = rate(tx, currency, date)?;
    scale.mul_div(rate.units, rate.value)
}

/// Both rates for `mcalc::money`, multiplied so that nothing has to be divided. Only their relation counts there.
fn pair(tx: &mut Tx, from: i64, to: i64, date: Date) -> Res<(Dec, Dec)> {
    if from == to {
        return Ok((Dec::ONE, Dec::ONE));
    }
    let (from, to) = (rate(tx, from, date)?, rate(tx, to, date)?);
    Ok((from.units.mul(to.value)?, to.units.mul(from.value)?))
}

fn quote_units(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.link(RATES, *id, "currency_id")?.is_some() {
            let units = tx.int(RATES, *id, "currency_id.quote_units")?;
            tx.assign(RATES, *id, "units", units)?;
        }
    }
    Ok(())
}

fn check_rate(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if !tx.dec(RATES, *id, "value")?.is_positive() {
            return Err(refuse("'환율'은 0보다 커야 합니다."));
        }
        limit::check(tx, RATES, *id, &[("value", "환율")])?;
        if tx.int(RATES, *id, "units")? < 1 {
            return Err(refuse("'단위'는 1 이상이어야 합니다."));
        }
        let own = tx.link(RATES, *id, "company_id.currency_id")?;
        if own == tx.link(RATES, *id, "currency_id")? {
            return Err(refuse("회사 통화에는 환율을 적지 않습니다."));
        }
    }
    Ok(())
}

fn warn_if_odd(tx: &mut Tx, id: i64) -> Res<()> {
    let (units, value) = (tx.int(RATES, id, "units")?, tx.dec(RATES, id, "value")?);
    let (Some(currency), Some(date)) = (
        tx.link(RATES, id, "currency_id")?,
        tx.date(RATES, id, "date")?,
    ) else {
        return Ok(());
    };
    let earlier = field("currency_id")
        .eq(currency)
        .and(field("company_id").eq(tx.link(RATES, id, "company_id")?))
        .and(field("date").lt(date));
    let Some(last) = tx.find(RATES, earlier)? else {
        return Ok(());
    };
    if units < 1 || !value.is_positive() {
        return Ok(());
    }
    let last_units = Dec::from_int(tx.int(RATES, last, "units")?)?;
    let last = tx
        .dec(RATES, last, "value")?
        .mul_div(Dec::ONE, last_units)?;
    let now = value.mul_div(Dec::ONE, Dec::from_int(units)?)?;
    let limit = last.mul_div(Dec::from(ODD_PERCENT), Dec::from(100))?;
    if now.sub(last)?.abs()? > limit {
        tx.notice("직전 환율과 20% 넘게 차이가 납니다. 단위와 값을 확인해 주십시오.");
    }
    Ok(())
}

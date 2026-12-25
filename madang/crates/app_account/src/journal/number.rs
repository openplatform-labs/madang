//! The numbers of entries. One is given when an entry is posted, in the same transaction, so there are no gaps.

use super::{COUNTS, MODEL};
use crate::{READER, refuse};
use mbase::{Date, Res};
use mcalc::ledger;
use mkernel::*;

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.model(COUNTS, "전표 번호")
        .field(
            "journal_id",
            many2one("분개장", MODEL).required().on_delete_restrict(),
        )
        .field("series", text("번호의 앞부분").required())
        .field("last", integer("마지막 번호"))
        .title("series")
        .unique(&["journal_id", "series"], "같은 번호 기록이 이미 있습니다.")
        .permit(READER, "r", field("journal_id").allows(Access::Read))
        .done()
}

pub(crate) struct Number {
    pub series: String,
    pub number: i64,
    pub name: String,
}

/// What numbers of this day begin with.
pub(crate) fn series(tx: &mut Tx, journal: i64, is_refund: bool, date: Date) -> Res<String> {
    let mut code = tx.text(MODEL, journal, "code")?;
    if is_refund {
        let own = tx.text(MODEL, journal, "refund_code")?;
        if !own.is_empty() {
            code = own;
        }
    }
    let (year, month, _) = date.ymd();
    Ok(match tx.text(MODEL, journal, "restart")?.as_str() {
        "month" => format!("{code}/{year}/{month:02}/"),
        _ => format!("{code}/{year}/"),
    })
}

/// Refuses an archived journal for something new.
pub(crate) fn check_used(tx: &mut Tx, journal: i64) -> Res<()> {
    if !tx.flag(MODEL, journal, "active")? {
        return Err(refuse("보관한 분개장에는 전기할 수 없습니다."));
    }
    Ok(())
}

pub(crate) fn next(tx: &mut Tx, journal: i64, is_refund: bool, date: Date) -> Res<Number> {
    let series = series(tx, journal, is_refund, date)?;
    let known = field("journal_id")
        .eq(journal)
        .and(field("series").eq(series.as_str()));
    let count = match tx.find(COUNTS, known)? {
        Some(count) => count,
        None => {
            let vals = vals! { "journal_id" => journal, "series" => series.as_str() };
            tx.create(COUNTS, vals)?
        }
    };
    let number = ledger::next_number(tx.int(COUNTS, count, "last")?)?;
    tx.set(COUNTS, count, "last", number)?;
    let is_monthly = tx.text(MODEL, journal, "restart")? == "month";
    let name = if is_monthly {
        format!("{series}{number:04}")
    } else {
        format!("{series}{number:05}")
    };
    Ok(Number {
        series,
        number,
        name,
    })
}

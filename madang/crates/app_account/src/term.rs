//! Payment terms: in which parts and until when a document is paid.

mod screens;

pub(crate) use screens::screens;

use crate::{MANAGER, refuse};
use app_base::{USER, currency};
use mbase::{Date, Dec, Error, Res};
use mcalc::terms::{self, Due, Installment, Portion, Term};
use mkernel::*;

pub const MODEL: &str = "account.payment.term";
pub(crate) const LINE: &str = "account.payment.term.line";

/// For `Field::reads` of a computation with payment terms.
pub const READS: &[&str] = &[MODEL, LINE];

const PORTIONS: [(&str, &str); 2] = [("percent", "비율(%)"), ("fixed", "금액")];
const DUES: [(&str, &str); 4] = [
    ("days", "작성일부터 며칠 뒤"),
    ("month_end", "이달 말일부터 며칠 뒤"),
    ("next_month_end", "다음 달 말일부터 며칠 뒤"),
    ("next_month_day", "다음 달의 정해진 날"),
];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "결제 조건")
        .field("name", text("이름").required())
        .field("line_ids", one2many("나누기", LINE, "term_id").copy())
        .field(
            "summary",
            text("풀이").compute(
                summary,
                &[
                    "line_ids.portion",
                    "line_ids.value",
                    "line_ids.due",
                    "line_ids.days",
                    "line_ids.day",
                ],
            ),
        )
        .field("sequence", integer("순서").default(10))
        .field("active", boolean("사용").default(true))
        .order("sequence, id")
        .unique(&["name"], "'이름'이 같은 결제 조건이 이미 있습니다.")
        .constraint(
            &[
                "line_ids.portion",
                "line_ids.value",
                "line_ids.due",
                "line_ids.days",
                "line_ids.day",
            ],
            check,
        )
        .permit(USER, "r", Domain::All)
        .permit(MANAGER, "crud", Domain::All)
        .done()?;
    b.model(LINE, "결제 조건의 나누기")
        .field(
            "term_id",
            many2one("결제 조건", MODEL).required().on_delete_cascade(),
        )
        .field("sequence", integer("순서").default(10))
        .field(
            "portion",
            choice("나누는 방법", &PORTIONS)
                .required()
                .default("percent"),
        )
        .field("value", decimal("비율 또는 금액").digits(4).default(100))
        .field("due", choice("기한", &DUES).required().default("days"))
        .field("days", integer("일수"))
        .field(
            "day",
            integer("날").help("다음 달의 몇째 날인지입니다. 0이면 그 전달의 말일입니다."),
        )
        .order("sequence, id")
        .permit(USER, "r", Domain::All)
        .permit(MANAGER, "crud", Domain::All)
        .done()
}

/// What has to be paid until when. Without a term everything is due at once.
pub fn installments(
    tx: &mut Tx,
    term: Option<i64>,
    total: Dec,
    currency: i64,
    from: Date,
) -> Res<Vec<Installment>> {
    let Some(term) = term else {
        return Ok(vec![Installment {
            due: from,
            amount: total,
        }]);
    };
    let step = currency::step(tx, currency)?;
    let lines = engine(tx, term)?;
    terms::installments(&lines, total, from, step)
}

/// The day when everything is due.
pub fn last_due(tx: &mut Tx, term: i64, from: Date) -> Res<Date> {
    let mut last = from;
    for line in engine(tx, term)? {
        last = last.max(line.due.date(from)?);
    }
    Ok(last)
}

fn engine(tx: &mut Tx, term: i64) -> Res<Vec<Term>> {
    tx.sudo(|tx| {
        let mut lines = Vec::new();
        for id in tx.links(MODEL, term, "line_ids")? {
            lines.push(line(tx, id)?);
        }
        Ok(lines)
    })
}

fn line(tx: &mut Tx, id: i64) -> Res<Term> {
    let value = tx.dec(LINE, id, "value")?;
    let days = i32::try_from(tx.int(LINE, id, "days")?).map_err(|_| Error::Overflow)?;
    let day = u32::try_from(tx.int(LINE, id, "day")?).map_err(|_| Error::Overflow)?;
    Ok(Term {
        portion: match tx.text(LINE, id, "portion")?.as_str() {
            "fixed" => Portion::Fixed(value),
            _ => Portion::Percent(value),
        },
        due: match tx.text(LINE, id, "due")?.as_str() {
            "month_end" => Due::MonthEnd(days),
            "next_month_end" => Due::NextMonthEnd(days),
            "next_month_day" => Due::DayOfNextMonth { days, day },
            _ => Due::Days(days),
        },
    })
}

fn check(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        for line in tx.links(MODEL, *id, "line_ids")? {
            if !(0..=3650).contains(&tx.int(LINE, line, "days")?) {
                return Err(refuse("'일수'는 0부터 3650까지입니다."));
            }
            if !(0..=31).contains(&tx.int(LINE, line, "day")?) {
                return Err(refuse("'날'은 0부터 31까지입니다."));
            }
        }
        terms::check(&engine(tx, *id)?)?;
    }
    Ok(())
}

fn summary(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let lines = tx.links(MODEL, *id, "line_ids")?;
        let is_whole = lines.len() == 1;
        let mut parts = Vec::new();
        for line in lines {
            let when = when(tx, line)?;
            if is_whole {
                parts.push(when);
                continue;
            }
            let value = tx.dec(LINE, line, "value")?;
            let digits = mcalc::money::digits(value);
            let share = match tx.text(LINE, line, "portion")?.as_str() {
                "fixed" => value.grouped(digits),
                _ => format!("{}%", value.fixed(digits)),
            };
            parts.push(format!("{share} {when}"));
        }
        tx.assign(MODEL, *id, "summary", parts.join(", "))?;
    }
    Ok(())
}

fn when(tx: &mut Tx, line: i64) -> Res<String> {
    let days = tx.int(LINE, line, "days")?;
    let day = tx.int(LINE, line, "day")?;
    Ok(match (tx.text(LINE, line, "due")?.as_str(), days) {
        ("month_end", 0) => "이달 말일".to_string(),
        ("month_end", _) => format!("이달 말일부터 {days}일 뒤"),
        ("next_month_end", 0) => "다음 달 말일".to_string(),
        ("next_month_end", _) => format!("다음 달 말일부터 {days}일 뒤"),
        ("next_month_day", 0) if day == 0 => "이달 말일".to_string(),
        ("next_month_day", 0) => format!("다음 달 {day}일"),
        ("next_month_day", _) if day == 0 => format!("{days}일 뒤 그달 말일"),
        ("next_month_day", _) => format!("{days}일 뒤 그다음 달 {day}일"),
        (_, 0) => "바로".to_string(),
        _ => format!("{days}일 안"),
    })
}

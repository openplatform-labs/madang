//! The hours that went into the work, at the standard rate of a grade. The company has no payroll here, so this money is
//! not in the ledger and is always shown apart from what was spent. A rate belongs to a grade and never to a person: from
//! the labour of a project nobody can work out what somebody earns.

mod grade;

pub use grade::{GRADE, RATE};

use crate::{MANAGER, OWNER, USER, element, job, must, refuse, snapshot};
use app_base::{currency, limit};
use mbase::{Date, Dec, Error, Res};
use mcalc::money;
use mkernel::*;

pub const MODEL: &str = "job.time";
const DAY: i32 = 24;

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    grade::register(b)?;
    b.model(MODEL, "투입 시간")
        .field(
            "element_id",
            many2one("작업", element::MODEL)
                .required()
                .on_delete_restrict()
                .limit_to(field("is_leaf").eq(true)),
        )
        .field("job_id", related("프로젝트", "element_id.job_id").stored())
        .field(
            "company_id",
            related("회사", "element_id.company_id").stored(),
        )
        .field(
            "currency_id",
            related("통화", "element_id.job_id.company_id.currency_id").stored(),
        )
        .field("date", date("날짜").required().default(today()).indexed())
        .field(
            "user_id",
            many2one("사람", "res.users")
                .on_delete_restrict()
                .default(me())
                .help("비워 두면 이름을 적지 않는 현장 인원입니다. 그때는 직급을 고르고 여러 사람의 시간을 더해 적습니다."),
        )
        .field(
            "hours",
            decimal("시간").digits(2).required(),
        )
        .field(
            "grade_id",
            many2one("직급", GRADE)
                .on_delete_restrict()
                .groups(&[OWNER])
                .help("사람을 적으면 그 사람의 직급입니다."),
        )
        .field("note", text("한 일"))
        .field(
            "rate",
            money("표준 단가", "currency_id")
                .readonly()
                .no_copy()
                .groups(&[OWNER])
                .help("그날의 단가를 적어 둔 것입니다. 나중에 단가가 바뀌어도 그대로입니다."),
        )
        .field(
            "cost",
            money("투입 노무", "currency_id")
                .compute(cost, &["hours", "rate"])
                .stored()
                .groups(&[OWNER]),
        )
        .order("date desc, id desc")
        .search_by(&["note", "element_id.name"])
        .private_names()
        .constraint(&["hours", "date", "user_id"], check)
        .on_create(added)
        .on_change(&["hours"], check_part)
        .on_change(&["element_id", "date"], keep_place)
        .on_change(&["user_id", "grade_id"], priced)
        .on_change(&["hours", "note", "user_id", "grade_id"], keep_closed)
        .on_delete(keep_closed)
        .permit(
            USER,
            "crud",
            field("user_id")
                .eq(me())
                .and(field("element_id").allows(Access::Read)),
        )
        .permit(OWNER, "crud", job::led_by_me("element_id.job_id.user_id"))
        .permit(MANAGER, "crud", Domain::All)
        .restrict("crud", in_my_companies())
        .done()?;
    b.extend(element::MODEL)
        .field("time_ids", one2many("투입 시간", MODEL, "element_id"))
        .done()?;
    b.secret_model(MODEL);
    Ok(())
}

pub(crate) fn names(tx: &mut Tx, element: i64) -> Res<bool> {
    Ok(tx.count(MODEL, field("element_id").eq(element))? > 0)
}

/// What the hours of an element come to, until now or the end of a day. Runs without the rights of the user.
pub(crate) fn labour(tx: &mut Tx, element: i64, day: Option<Date>) -> Res<Dec> {
    tx.sudo(|tx| {
        let mut own = field("element_id").eq(element);
        if let Some(day) = day {
            own = own.and(field("date").le(day));
        }
        let own = tx.search(MODEL, own)?;
        tx.sum(MODEL, &own, "cost")
    })
}

fn cost(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let step = match tx.link(MODEL, *id, "currency_id")? {
            Some(currency) => currency::step(tx, currency)?,
            None => Dec::ONE,
        };
        let cost = tx
            .dec(MODEL, *id, "hours")?
            .mul(tx.dec(MODEL, *id, "rate")?)?;
        tx.assign(MODEL, *id, "cost", money::round(cost, step)?)?;
    }
    Ok(())
}

fn check(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        limit::check(tx, MODEL, *id, &[("cost", "투입 노무")])?;
        if !tx.dec(MODEL, *id, "hours")?.is_positive() {
            return Err(refuse("'시간'은 0보다 커야 합니다."));
        }
        let Some(user) = tx.link(MODEL, *id, "user_id")? else {
            continue;
        };
        let same = field("user_id")
            .eq(user)
            .and(field("date").eq(tx.date(MODEL, *id, "date")?));
        let same = tx.search(MODEL, same)?;
        if tx.sum(MODEL, &same, "hours")? > Dec::from(DAY) {
            return Err(Error::Invalid(format!(
                "한 사람이 하루에 적을 수 있는 시간은 모두 더해 {DAY}시간까지입니다."
            )));
        }
    }
    Ok(())
}

/// Hours cost money, so they are not for everybody who may see the element.
fn check_part(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let element = must(tx.link(MODEL, *id, "element_id")?, "작업")?;
        element::check_part(tx, element, "시간을 적을")?;
    }
    Ok(())
}

fn added(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    check_part(tx, ids)?;
    for id in ids {
        let element = must(tx.link(MODEL, *id, "element_id")?, "작업")?;
        if !tx.flag(element::MODEL, element, "is_leaf")? {
            return Err(refuse("시간은 맨 아래 작업에만 적습니다."));
        }
    }
    keep_closed(tx, ids)?;
    priced(tx, ids)
}

/// The day that it leaves may be recorded already, and a change doesn't tell what it was.
fn keep_place(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if !tx.is_new(MODEL, *id)? {
            return Err(refuse(
                "시간을 다른 작업이나 날로 옮길 수 없습니다. 지우고 새로 적으십시오.",
            ));
        }
    }
    Ok(())
}

/// Writes down the rate of that day. A later change of the rates leaves it alone.
fn priced(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let date = must(tx.date(MODEL, *id, "date")?, "날짜")?;
        if date > tx.today() {
            return Err(refuse("'날짜'는 오늘보다 늦을 수 없습니다."));
        }
        let company = must(tx.link(MODEL, *id, "company_id")?, "회사")?;
        let grade = match tx.link(MODEL, *id, "user_id")? {
            Some(user) => grade::of_user(tx, user, company)?.ok_or_else(|| {
                refuse("이 사람의 직급이 정해지지 않았습니다. 수주 프로젝트 관리자가 '직급과 표준 단가'에서 사람을 넣어야 합니다.")
            })?,
            None => must(tx.link(MODEL, *id, "grade_id")?, "직급")?,
        };
        let rate = grade::rate_on(tx, grade, company, date)?;
        let is_known =
            tx.link(MODEL, *id, "grade_id")? == Some(grade) && tx.dec(MODEL, *id, "rate")? == rate;
        if !is_known {
            let vals = vals! { "grade_id" => grade, "rate" => rate };
            tx.sudo(|tx| tx.write(MODEL, &[*id], vals))?;
        }
    }
    Ok(())
}

/// Nothing changes any more up to a day whose figures are recorded.
fn keep_closed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let own = must(tx.link(MODEL, *id, "job_id")?, "프로젝트")?;
        let date = must(tx.date(MODEL, *id, "date")?, "날짜")?;
        snapshot::check_open(tx, own, date)?;
    }
    Ok(())
}

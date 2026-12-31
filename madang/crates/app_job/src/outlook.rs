//! What is still to be spent, where somebody knows better than the budget. It is said as an amount on a day, and what it
//! means is where the element will end: what was known on that day and what was still to come. So an order that comes
//! later is not counted twice.

use crate::{MANAGER, OWNER, cost, element, job, must, progress, refuse, snapshot};
use app_base::limit;
use mbase::{Date, Dec, Res};
use mkernel::*;

pub const MODEL: &str = "job.outlook";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "남은 예상")
        .field(
            "element_id",
            many2one("작업", element::MODEL)
                .required()
                .on_delete_restrict(),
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
        .field(
            "date",
            date("적은 날").required().default(today()).readonly(),
        )
        .field(
            "is_off",
            boolean("셈으로").help("예산에서 셈하는 것으로 돌렸습니다."),
        )
        .field("rest", money("앞으로 더 들 돈", "currency_id"))
        .field(
            "upto",
            money("예상 완료 원가", "currency_id")
                .readonly()
                .help("그때까지의 약정, 확보, 실적, 투입 노무에 앞으로 더 들 돈을 더한 것입니다."),
        )
        .field("note", multiline("까닭"))
        .field(
            "by_id",
            many2one("적은 사람", "res.users")
                .on_delete_restrict()
                .default(me())
                .readonly(),
        )
        .order("date desc, id desc")
        .private_names()
        .constraint(&["rest", "upto"], check)
        .on_create(added)
        .on_change(
            &[
                "element_id",
                "date",
                "is_off",
                "rest",
                "upto",
                "note",
                "by_id",
            ],
            keep,
        )
        .on_delete(keep)
        .permit(OWNER, "cr", job::led_by_me("element_id.job_id.user_id"))
        .permit(MANAGER, "cr", Domain::All)
        .restrict("crud", in_my_companies())
        .done()?;
    b.extend(element::MODEL)
        .field("outlook_ids", one2many("남은 예상", MODEL, "element_id"))
        .done()?;
    b.secret_model(MODEL);
    Ok(())
}

fn check(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        limit::check(tx, MODEL, *id, &[("rest", "앞으로 더 들 돈")])?;
        if tx.dec(MODEL, *id, "rest")?.is_negative() {
            return Err(refuse("'앞으로 더 들 돈'은 0보다 작을 수 없습니다."));
        }
    }
    Ok(())
}

fn added(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let element = must(tx.link(MODEL, *id, "element_id")?, "작업")?;
        if !tx.flag(element::MODEL, element, "is_leaf")? {
            return Err(refuse("남은 예상은 맨 아래 작업에만 적습니다."));
        }
        if tx.text(MODEL, *id, "note")?.trim().is_empty() {
            return Err(refuse("'까닭'을 적으십시오."));
        }
        progress::check_author(tx, MODEL, *id)?;
        let own = must(tx.link(element::MODEL, element, "job_id")?, "프로젝트")?;
        let date = must(tx.date(MODEL, *id, "date")?, "날")?;
        snapshot::check_open(tx, own, date)?;
    }
    Ok(())
}

fn keep(_: &mut Tx, _: &[i64]) -> Res<()> {
    Err(refuse(
        "적은 예상은 고치거나 지우지 않습니다. 새로 적으면 그것으로 셉니다.",
    ))
}

/// Says what will still be spent on an element, or with `None` that the budget says it again. With the rights of the
/// user.
pub fn say(tx: &mut Tx, element: i64, rest: Option<Dec>, note: &str) -> Res<i64> {
    let rest_of_it = rest.unwrap_or_default();
    let vals = vals! {
        "element_id" => element,
        "is_off" => rest.is_none(),
        "rest" => rest_of_it,
        "upto" => cost::figures(tx, element)?.all()?.add(rest_of_it)?,
        "note" => note,
    };
    tx.create(MODEL, vals)
}

/// Where the element will end, as it was said last. `None` if nobody has.
pub(crate) fn said(tx: &mut Tx, element: i64, day: Option<Date>) -> Res<Option<Dec>> {
    tx.sudo(|tx| {
        let mut own = field("element_id").eq(element);
        if let Some(day) = day {
            own = own.and(field("date").le(day));
        }
        let last = Query::new(own).order("date desc, id desc").page(0, 1);
        match tx.page(MODEL, &last)?.first() {
            Some(last) if !tx.flag(MODEL, *last, "is_off")? => {
                tx.dec(MODEL, *last, "upto").map(Some)
            }
            _ => Ok(None),
        }
    })
}

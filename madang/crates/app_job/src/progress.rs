//! How far the work is. It is measured on the lowest elements, from time to time, and each reading stays as it was
//! written. How much was spent never says how much is done.

mod reading;
mod steps;
mod tally;
mod write;

pub use reading::{Standing, WHOLE, standing};
pub(crate) use tally::{catch_up, counted};
pub use write::{Said, write};
pub(crate) use write::{check_author, prefill};

use crate::{MANAGER, OWNER, USER, element, job};
use mbase::{Dec, Res};
use mkernel::*;

pub const MODEL: &str = "job.progress";
pub const STEP: &str = "job.step";
/// How an element is measured.
pub const QUANTITY: &str = "quantity";
pub const STEPS: &str = "steps";
pub const DIRECT: &str = "direct";
/// By what a team has finished. Another module counts it, see `Builder::take_tallies`.
pub const TASKS: &str = "tasks";
const WAYS: [(&str, &str); 4] = [
    (QUANTITY, "수량"),
    (STEPS, "단계"),
    (TASKS, "팀의 작업"),
    (DIRECT, "책임자가 적음"),
];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    steps::register(b)?;
    readings(b)?;
    b.take_tallies(element::MODEL, tally::follow, element::check_joins);
    b.extend(element::MODEL)
        .field(
            "way",
            choice("진척 재는 법", &WAYS)
                .default(DIRECT)
                .required()
                .tracked()
                .help("수량은 한 것 ÷ 할 것, 단계는 끝난 단계의 몫을 더한 것입니다. 팀의 작업은 이 작업에 이어진 일 가운데 끝난 것의 비율이고, 일이 끝나면 저절로 적힙니다. '책임자가 적음'은 책임자가 비율과 근거를 적습니다. 쓴 돈으로는 재지 않습니다."),
        )
        .field(
            "goal",
            decimal("할 수량")
                .tracked()
                .help("진척을 수량으로 잴 때 다 하면 얼마인지입니다."),
        )
        .field("goal_unit", text("수량의 단위").tracked())
        .field("step_ids", one2many("단계", STEP, "element_id").copy())
        .field("progress_ids", one2many("진척", MODEL, "element_id"))
        .field("percent", decimal("진척(%)").digits(2).stored())
        .field("measured_on", date("진척을 잰 날").stored())
        .field("begun_on", date("시작한 날").stored())
        .field("finished_on", date("끝난 날").stored())
        .compute(
            &["percent", "measured_on", "begun_on", "finished_on"],
            fill,
            &["progress_ids.percent", "progress_ids.date"],
        )
        .constraint(&["goal"], check_goal)
        .on_create(tally::check_way)
        .on_change(&["way"], tally::chosen)
        .action(
            Action::new("measure", "진척 적기", write::action)
                // Who only works on it changes nothing of the element. The reading has its own rights.
                .read_only()
                .visible_when(
                    field("is_leaf")
                        .eq(true)
                        .and(field("way").ne(TASKS))
                        .and(field("job_id.state").eq(job::OPEN)),
                )
                .groups(&[USER]),
        )
        .done()
}

fn readings(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "진척")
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
        .field("date", date("잰 날").required().default(today()).indexed())
        .field("way", choice("재는 법", &WAYS).required())
        .field("done", decimal("한 수량(누계)"))
        .field("percent", decimal("진척(%)").digits(2))
        .field("step_ids", many2many("끝난 단계", STEP))
        .field("what", text("무엇까지"))
        .field("note", multiline("근거"))
        .field(
            "by_id",
            many2one("적은 사람", "res.users")
                .on_delete_restrict()
                .default(me())
                .readonly(),
        )
        .order("date desc, id desc")
        .private_names()
        .on_create(write::check)
        .on_change(
            &[
                "element_id",
                "date",
                "way",
                "done",
                "percent",
                "step_ids",
                "what",
                "note",
                "by_id",
            ],
            write::keep,
        )
        .on_delete(write::leaves)
        .permit(USER, "cr", field("element_id").allows(Access::Read))
        .permit(OWNER, "d", job::led_by_me("element_id.job_id.user_id"))
        .permit(MANAGER, "crd", Domain::All)
        .restrict("crud", in_my_companies())
        .done()
}

fn fill(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let now = standing(tx, *id, None)?;
        tx.assign(element::MODEL, *id, "percent", now.percent)?;
        tx.assign(element::MODEL, *id, "measured_on", now.measured_on)?;
        tx.assign(element::MODEL, *id, "begun_on", now.begun_on)?;
        tx.assign(element::MODEL, *id, "finished_on", now.finished_on)?;
    }
    Ok(())
}

fn check_goal(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.dec(element::MODEL, *id, "goal")? < Dec::ZERO {
            return Err(crate::refuse("'할 수량'은 0보다 작을 수 없습니다."));
        }
    }
    Ok(())
}

/// Whether anybody has measured it.
pub(crate) fn names(tx: &mut Tx, element: i64) -> Res<bool> {
    let own = field("element_id").eq(element);
    Ok(tx.count(MODEL, own.clone())? > 0 || tx.count(STEP, own)? > 0)
}

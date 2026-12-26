//! One synchronization, from what came to what was done.

use super::items;
use super::plan::{AccountStep, Act, Plan, Received, plan};
use super::{ITEM, MODEL, PART, RUN, apply, office, receive};
use crate::refuse;
use app_base::{SYSTEM, user};
use mbase::{Error, Res};
use mkernel::*;

const STATES: [(&str, &str); 4] = [
    ("receiving", "받는 중"),
    ("waiting", "승인 대기"),
    ("applied", "적용함"),
    ("dropped", "버림"),
];

/// How a synchronization ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    /// What came can't be used. Nothing of it is left.
    Broken(String),
    /// Everything is as it was.
    Same,
    Applied,
    /// An administrator has to look at it.
    Waiting,
}

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.model(RUN, "동기화 기록")
        .field(
            "directory_id",
            many2one("연결", MODEL).required().on_delete_cascade(),
        )
        .field("name", text("이름").required())
        .field("started", datetime("받은 때").required())
        .field(
            "state",
            choice("상태", &STATES).default("receiving").required(),
        )
        .field("finished", datetime("끝난 때"))
        .field("people", integer("받은 사람"))
        .field("made", integer("새로"))
        .field("changed", integer("고침"))
        .field("gone", integer("퇴사"))
        .field("back", integer("복귀"))
        .field("held", integer("보류"))
        .field("reason", multiline("멈춘 까닭"))
        .field("may_approve", boolean("승인할 수 있음"))
        .field("mark", text("계획의 표시").groups(&[]))
        .field("user_id", many2one("정한 사람", user::MODEL))
        .field("item_ids", one2many("사람마다 할 일", ITEM, "run_id"))
        .order("id desc")
        .action(
            of_admin(Action::new("approve", "승인하고 적용", approve))
                .visible_when(waiting().and(field("may_approve").eq(true)))
                .ask("이 계획대로 사원, 계정, 권한을 바꿀까요? 한꺼번에 되돌리는 방법은 없습니다."),
        )
        .action(of_admin(Action::new("drop", "버리기", drop_it)).visible_when(waiting()))
        .action(of_admin(Action::new(
            "show_items",
            "사람마다 보기",
            show_items,
        )))
        .permit(SYSTEM, "r", Domain::All)
        .done()?;
    // The text as it came. It goes away with the decision.
    b.model(PART, "받은 자료")
        .field(
            "run_id",
            many2one("기록", RUN).required().on_delete_cascade(),
        )
        .field("kind", text("종류").required())
        .field("number", integer("차례"))
        .field("body", multiline("내용"))
        .title("kind")
        .order("id")
        .done()
}

pub(super) fn waiting() -> Domain {
    field("state").eq("waiting")
}

/// They change what the administrator may only read.
pub(super) fn of_admin(action: Action) -> Action {
    action.groups(&[SYSTEM]).sudo().read_only()
}

pub(super) fn directory_of(tx: &mut Tx, run: i64) -> Res<i64> {
    let directory = tx.link(RUN, run, "directory_id")?;
    directory.ok_or_else(|| Error::Bug(format!("the run {run} has no directory")))
}

/// Carries the plan out if nothing speaks against it.
pub(super) fn decide(tx: &mut Tx, run: i64, received: &Received) -> Res<End> {
    let directory = directory_of(tx, run)?;
    tx.set(RUN, run, "people", received.people.len())?;
    let mut plan = plan(&office::read(tx, directory)?, received);
    if plan.stops.is_empty() {
        let source = source(tx, run)?;
        let done = tx.attempt(|tx| apply::carry_out(tx, directory, &source, &plan.steps));
        match done {
            Ok(()) => return complete(tx, run, directory, &plan),
            Err(error @ (Error::Storage(_) | Error::Bug(_))) => return Err(error),
            Err(error) => plan.stops.push(super::plan::Stop {
                reason: format!("적용하다가 멈췄습니다. {}", error.user_message()),
                may_approve: false,
            }),
        }
    }
    wait(tx, run, directory, &plan)
}

fn source(tx: &mut Tx, run: i64) -> Res<String> {
    Ok(format!(
        "'{}' 동기화",
        tx.text(RUN, run, "directory_id.name")?
    ))
}

fn complete(tx: &mut Tx, run: i64, directory: i64, plan: &Plan) -> Res<End> {
    let now = tx.now();
    tx.set(MODEL, directory, "last_success", now)?;
    let others = tx.search(RUN, others(directory, run))?;
    tx.delete(RUN, &others)?;
    let held = held_mark(plan);
    if !plan.has_effect() && tx.text(MODEL, directory, "held_mark")? == held {
        tx.delete(RUN, &[run])?;
        return Ok(End::Same);
    }
    items::close(tx, directory)?;
    tx.set(MODEL, directory, "held_mark", held)?;
    write(tx, run, plan)?;
    items::write(tx, run, plan)?;
    forget(tx, run)?;
    let vals = vals! { "state" => "applied", "finished" => now, "may_approve" => false };
    tx.write(RUN, &[run], vals)?;
    Ok(End::Applied)
}

/// A newer one takes the place of the one that waited. If it says the same, the old one stays, since somebody may be
/// reading it.
fn wait(tx: &mut Tx, run: i64, directory: i64, plan: &Plan) -> Res<End> {
    let mark = mark(&format!("{plan:?}"));
    let olders = tx.search(RUN, others(directory, run))?;
    for older in &olders {
        if tx.text(RUN, *older, "mark")? == mark {
            forget(tx, *older)?;
            let parts = tx.search(PART, field("run_id").eq(run))?;
            tx.write(PART, &parts, vals! { "run_id" => *older })?;
            let vals = vals! {
                "name" => tx.text(RUN, run, "name")?,
                "started" => tx.datetime(RUN, run, "started")?,
            };
            tx.write(RUN, &[*older], vals)?;
            tx.delete(RUN, &[run])?;
            return Ok(End::Waiting);
        }
    }
    tx.delete(RUN, &olders)?;
    items::close(tx, directory)?;
    // Whoever is held is listed anew with the next one that is carried out.
    tx.set(MODEL, directory, "held_mark", "")?;
    show(tx, run, plan)?;
    Ok(End::Waiting)
}

fn others(directory: i64, run: i64) -> Domain {
    field("directory_id")
        .eq(directory)
        .and(field("id").ne(run))
        .and(waiting())
}

/// Writes down a plan that waits.
fn show(tx: &mut Tx, run: i64, plan: &Plan) -> Res<()> {
    write(tx, run, plan)?;
    items::write(tx, run, plan)?;
    let reasons = plan.stops.iter().map(|stop| stop.reason.as_str());
    let vals = vals! {
        "state" => "waiting",
        "reason" => reasons.collect::<Vec<&str>>().join("\n"),
        "may_approve" => plan.may_approve(),
        "mark" => mark(&format!("{plan:?}")),
    };
    tx.write(RUN, &[run], vals)
}

fn write(tx: &mut Tx, run: i64, plan: &Plan) -> Res<()> {
    let vals = vals! {
        "made" => plan.count(Act::New),
        "changed" => plan.count(Act::Change),
        "gone" => plan.count(Act::Leave),
        "back" => plan.count(Act::Back),
        "held" => plan.held(),
    };
    tx.write(RUN, &[run], vals)
}

fn forget(tx: &mut Tx, run: i64) -> Res<()> {
    let parts = tx.search(PART, field("run_id").eq(run))?;
    tx.delete(PART, &parts)
}

/// Compares what waits with the office as it is now. Gives the plan and whether it is still the one that is shown.
fn again(tx: &mut Tx, run: i64) -> Res<(Plan, bool)> {
    let directory = directory_of(tx, run)?;
    let received = receive::read(tx, run)?;
    let plan = plan(&office::read(tx, directory)?, &received);
    let is_same = tx.text(RUN, run, "mark")? == mark(&format!("{plan:?}"));
    Ok((plan, is_same))
}

/// Shows the plan as it is after something was changed here.
pub(super) fn refresh(tx: &mut Tx, run: i64) -> Res<()> {
    let (plan, is_same) = again(tx, run)?;
    if is_same {
        return Ok(());
    }
    let items = tx.search(ITEM, field("run_id").eq(run))?;
    tx.delete(ITEM, &items)?;
    show(tx, run, &plan)
}

fn approve(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let run = crate::employee::only_one(ids)?;
    let (plan, is_same) = again(tx, run)?;
    if !is_same {
        refresh(tx, run)?;
        return Ok(Outcome::Notice(
            "그 사이에 마당에서 바뀐 것이 있어 계획을 다시 세웠습니다. 다시 확인하고 승인하십시오."
                .to_string(),
        ));
    }
    if !plan.may_approve() {
        return Err(refuse(
            "이 계획은 승인할 수 없습니다. 멈춘 까닭을 보십시오.",
        ));
    }
    let me = tx.uid();
    let closes_me = |step: &super::plan::Step| {
        step.account == Some(me) && matches!(step.access, AccountStep::Close { .. })
    };
    if plan.steps.iter().any(closes_me) {
        return Err(refuse(
            "승인하는 사람의 계정을 막는 계획입니다. 다른 시스템 관리자가 승인해야 합니다.",
        ));
    }
    let directory = directory_of(tx, run)?;
    let source = source(tx, run)?;
    apply::carry_out(tx, directory, &source, &plan.steps)?;
    tx.set(RUN, run, "user_id", me)?;
    let end = complete(tx, run, directory, &plan)?;
    if end == End::Same {
        return Ok(Outcome::open(MODEL, directory));
    }
    Ok(Outcome::Notice("동기화를 적용했습니다.".to_string()))
}

fn drop_it(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let run = crate::employee::only_one(ids)?;
    forget(tx, run)?;
    let items = tx.search(ITEM, field("run_id").eq(run))?;
    tx.write(ITEM, &items, vals! { "is_open" => false })?;
    let (now, me) = (tx.now(), tx.uid());
    let vals = vals! {
        "state" => "dropped", "finished" => now, "user_id" => me, "may_approve" => false,
    };
    tx.write(RUN, &[run], vals)?;
    Ok(Outcome::Notice(
        "계획을 버렸습니다. 다음 동기화가 새로 세웁니다.".to_string(),
    ))
}

fn show_items(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let run = crate::employee::only_one(ids)?;
    let _ = tx;
    Ok(Outcome::OpenList {
        model: ITEM.to_string(),
        domain: field("run_id").eq(run),
        title: "사람마다 할 일".to_string(),
    })
}

/// Who is held and why. As long as it is the same, there is no news.
fn held_mark(plan: &Plan) -> String {
    let held = plan.steps.iter().filter(|step| !step.reasons.is_empty());
    let held: Vec<String> = held
        .map(|step| format!("{} {:?} {:?}", step.key, step.reasons, step.candidate))
        .collect();
    if held.is_empty() {
        String::new()
    } else {
        mark(&held.join("\n"))
    }
}

/// A short number for a long text (FNV-1a). It only tells whether something is the same, and nobody gains by a mistake.
fn mark(text: &str) -> String {
    let start: u64 = 0xcbf2_9ce4_8422_2325;
    let hash = text.bytes().fold(start, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    format!("{hash:x}")
}

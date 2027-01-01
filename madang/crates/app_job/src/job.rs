//! A project: for whom, who is in charge, who works on it, and whether it still goes on.

use crate::{MANAGER, OWNER, USER, WRITERS, element, progress, refuse};
use app_base::{company, partner};
use mbase::Res;
use mkernel::*;

pub const MODEL: &str = "job.job";
pub(crate) const OPEN: &str = "open";
pub(crate) const DONE: &str = "done";

/// Whether the user has a part in the project. More people may see one, to choose it on their documents. Of the program
/// itself nobody asks.
pub(crate) fn has_part(tx: &mut Tx, job: i64) -> Res<bool> {
    if tx.is_program() {
        return Ok(true);
    }
    let part = if tx.has_group(MANAGER)? {
        Domain::All
    } else if tx.has_group(USER)? {
        on_it()
    } else {
        return Ok(false);
    };
    let own = field("id").eq(job).and(part).and(in_my_companies());
    Ok(tx.sudo(|tx| tx.count(MODEL, own))? > 0)
}

fn on_it() -> Domain {
    led_by_me("user_id").or(field("member_ids").eq(me()))
}

/// Of the user who is in charge.
pub(crate) fn led_by_me(path: &str) -> Domain {
    field(path).eq(me())
}

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    b.sequence(Sequence::new(MODEL, "수주 프로젝트", "J{yy}{month}-"));
    let states = [(OPEN, "진행 중"), (DONE, "준공")];
    let mut model = b
        .model(MODEL, "수주 프로젝트")
        .field("name", text("이름").required().tracked())
        .field("code", text("번호").readonly().no_copy().numbered(MODEL))
        .field(
            "partner_id",
            many2one("고객", partner::MODEL)
                .on_delete_restrict()
                .check_company(),
        )
        .field(
            "user_id",
            many2one("책임자", "res.users")
                .required()
                .on_delete_restrict()
                .default(me())
                .tracked()
                .help("이 사람만 이 프로젝트의 약정과 실적을 봅니다. 수주 프로젝트 관리 권한이 있는 사람은 모두 봅니다."),
        )
        .field(
            "member_ids",
            many2many("함께 하는 사람", "res.users")
                .help("작업을 봅니다. 금액은 보지 못합니다."),
        )
        .field(
            "company_id",
            many2one("회사", company::MODEL)
                .required()
                .on_delete_restrict()
                .default(my_company()),
        )
        .field(
            "state",
            choice("상태", &states)
                .default(OPEN)
                .required()
                .readonly()
                .no_copy()
                .tracked()
                .indexed(),
        )
        .field("date", date("시작일").default(today()).no_copy())
        .field("due", date("납기").no_copy().tracked())
        .field("note", multiline("메모"))
        .field(
            "label",
            text("프로젝트")
                .compute(label, &["code", "name"])
                .stored(),
        )
        .title("label")
        .order("id desc")
        .search_by(&["label", "partner_id.label"])
        .logged()
        .private_names()
        .constraint(&["date", "due"], check_due)
        .on_change(&["company_id"], keep_company)
        .action(
            Action::new("finish", "준공", finish)
                .visible_when(field("state").eq(OPEN))
                .groups(&[OWNER]),
        )
        .action(
            Action::new("reopen", "다시 열기", reopen)
                .visible_when(field("state").eq(DONE))
                .groups(&[OWNER]),
        )
        .permit(USER, "r", on_it())
        .permit(OWNER, "crud", led_by_me("user_id"))
        .permit(MANAGER, "crud", Domain::All)
        .restrict("crud", in_my_companies());
    for group in WRITERS {
        model = model.permit(group, "r", Domain::All);
    }
    model.done()?;
    // Whoever has no projects should not see a field for them on every document.
    b.extend(company::MODEL)
        .field("job_ids", one2many("프로젝트", MODEL, "company_id"))
        .field(
            "has_jobs",
            boolean("프로젝트로 일함")
                .compute(has_jobs, &["job_ids"])
                .stored(),
        )
        .done()
}

fn has_jobs(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let has = !tx.links(company::MODEL, *id, "job_ids")?.is_empty();
        tx.assign(company::MODEL, *id, "has_jobs", has)?;
    }
    Ok(())
}

fn label(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let code = tx.text(MODEL, *id, "code")?;
        let name = tx.text(MODEL, *id, "name")?;
        tx.assign(MODEL, *id, "label", format!("{code} {name}").trim())?;
    }
    Ok(())
}

fn check_due(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let due = tx.date(MODEL, *id, "due")?;
        if due.is_some() && due < tx.date(MODEL, *id, "date")? {
            return Err(refuse("'납기'는 시작일보다 빠를 수 없습니다."));
        }
    }
    Ok(())
}

fn keep_company(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        for own in tx.links(MODEL, *id, "element_ids")? {
            if element::is_used(tx, own)? {
                return Err(refuse("문서가 있는 프로젝트의 회사는 바꿀 수 없습니다."));
            }
        }
    }
    Ok(())
}

fn finish(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    tx.write(MODEL, ids, vals! { "state" => DONE })?;
    Ok(Outcome::Done)
}

fn reopen(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    tx.write(MODEL, ids, vals! { "state" => OPEN })?;
    for id in ids {
        progress::catch_up(tx, *id)?;
    }
    Ok(Outcome::Done)
}

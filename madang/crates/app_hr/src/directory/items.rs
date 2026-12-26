//! What a synchronization does with each person, for an administrator to read.

use super::plan::{Act, Plan, Step};
use super::run::of_admin;
use super::{ITEM, RUN, link};
use crate::employee;
use app_base::{SYSTEM, user};
use mbase::Res;
use mkernel::*;

const ACTS: [(&str, &str); 5] = [
    ("new", "새로"),
    ("change", "고침"),
    ("leave", "퇴사"),
    ("back", "복귀"),
    ("hold", "보류"),
];

/// Somebody about whom an administrator has to decide something.
pub(super) fn held() -> Domain {
    field("is_open").eq(true).and(field("reason").is_set())
}

pub(super) fn register(b: &mut Builder) -> Res<()> {
    b.model(ITEM, "사람마다 할 일")
        .field(
            "run_id",
            many2one("동기화", RUN).required().on_delete_cascade(),
        )
        .field("name", text("이름").required())
        .field("login", text("AD의 로그인"))
        .field("key", text("AD의 ID").required())
        .field("act", choice("할 일", &ACTS).required())
        .field("changes", multiline("바뀌는 것"))
        .field("reason", multiline("보류한 까닭"))
        .field("company_id", many2one("회사", "res.company"))
        .field("employee_id", many2one("사원", employee::MODEL))
        .field("match_id", many2one("같은 사람일 수 있는 사원", employee::MODEL))
        .field("account_id", many2one("같은 사람일 수 있는 계정", user::MODEL))
        .field("is_open", boolean("정할 것").default(true))
        .field("may_link", boolean("이을 수 있음"))
        .order("run_id desc, act, name, id")
        .action(
            of_admin(Action::new("link", "같은 사람으로 잇기", link::link_items))
                .visible_when(field("is_open").eq(true).and(field("may_link").eq(true)))
                .ask("AD의 이 사람과 마당의 사람이 같은 사람입니까? 이으면 그 계정의 권한과 이력을 AD의 사람이 이어받습니다."),
        )
        .permit(SYSTEM, "r", Domain::All)
        .done()
}

pub(super) fn write(tx: &mut Tx, run: i64, plan: &Plan) -> Res<()> {
    let told = |step: &&Step| step.has_effect() || !step.reasons.is_empty();
    let steps = plan.steps.iter().filter(told);
    let rows = steps.map(|step| {
        let candidate = &step.candidate;
        vals! {
            "run_id" => run,
            "name" => if step.name.is_empty() { &step.key } else { &step.name },
            "login" => &step.login,
            "key" => &step.key,
            "act" => match step.act {
                Act::New => "new",
                Act::Leave => "leave",
                Act::Back => "back",
                Act::Hold => "hold",
                Act::Change | Act::Same => "change",
            },
            "changes" => step.words.join("\n"),
            "reason" => step.reasons.join("\n"),
            "company_id" => step.company,
            "employee_id" => step.employee,
            "match_id" => candidate.employee,
            "account_id" => candidate.account,
            "is_open" => !step.reasons.is_empty(),
            "may_link" => candidate.employee.is_some() || candidate.account.is_some(),
        }
    });
    tx.create_many(ITEM, rows.collect())?;
    Ok(())
}

/// The next synchronization says anew what is to be decided.
pub(super) fn close(tx: &mut Tx, directory: i64) -> Res<()> {
    let open = field("run_id.directory_id")
        .eq(directory)
        .and(field("is_open").eq(true));
    let open = tx.search(ITEM, open)?;
    tx.write(ITEM, &open, vals! { "is_open" => false })
}

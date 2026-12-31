//! What a project may cost. The first budget and every change of it are records of their own, with a reason and whoever
//! approved them. An approved one never changes again: what holds is the sum of all that are approved.

use crate::{MANAGER, OWNER, element, job, must, refuse};
use app_base::limit;
use mbase::crypto::{sha256, to_hex};
use mbase::{Dec, Error, Res};
use mkernel::*;
use std::collections::BTreeMap;

pub const MODEL: &str = "job.budget";
pub const LINE: &str = "job.budget.line";
pub const DRAFT: &str = "draft";
pub const WAITING: &str = "waiting";
pub const APPROVED: &str = "approved";

/// What an approval closes, for the head and for each line. The text of `fingerprint` is made of these, so they stay as
/// they are.
const HEAD: [&str; 5] = ["job_id", "turn", "reason", "approved_by_id", "approved_on"];
const LINES: [&str; 3] = ["element_id", "amount", "note"];

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    let states = [
        (DRAFT, "작성 중"),
        (WAITING, "승인 기다림"),
        (APPROVED, "승인"),
    ];
    let is_ready = || field("job_id.state").eq(job::OPEN);
    b.model(MODEL, "실행예산")
        .field(
            "job_id",
            many2one("프로젝트", job::MODEL)
                .required()
                .on_delete_cascade(),
        )
        .field(
            "state",
            choice("상태", &states)
                .default(DRAFT)
                .required()
                .readonly()
                .no_copy()
                .tracked()
                .indexed(),
        )
        .field(
            "turn",
            integer("차수")
                .readonly()
                .no_copy()
                .help("0이면 첫 예산이고, 그 뒤로는 몇 번째 변경인지입니다. 승인할 때 정해집니다."),
        )
        .field(
            "reason",
            multiline("바꾸는 까닭").help("첫 예산에는 비워 둘 수 있습니다."),
        )
        .field(
            "approved_by_id",
            many2one("승인한 사람", "res.users")
                .on_delete_restrict()
                .readonly()
                .no_copy(),
        )
        .field("approved_on", datetime("승인한 때").readonly().no_copy())
        .field("seal", text("봉인").readonly().no_copy().groups(&[]))
        .field("line_ids", one2many("작업별 금액", LINE, "budget_id").copy())
        .field("company_id", related("회사", "job_id.company_id").stored())
        .field(
            "currency_id",
            related("통화", "job_id.company_id.currency_id").stored(),
        )
        .field(
            "total",
            money("합계", "currency_id")
                .compute(total, &["line_ids.amount"])
                .stored(),
        )
        .field(
            "label",
            text("실행예산")
                .compute(label, &["job_id.label", "state", "turn"])
                .stored(),
        )
        .title("label")
        .order("job_id desc, turn, id")
        .search_by(&["label"])
        .logged()
        .private_names()
        .constraint(
            &[
                "job_id",
                "state",
                "turn",
                "reason",
                "approved_by_id",
                "approved_on",
                "seal",
                "line_ids.element_id",
                "line_ids.amount",
                "line_ids.note",
            ],
            check_seal,
        )
        .on_change(&["job_id"], keep_job)
        .on_change(&["reason"], keep_waiting)
        .on_change(&["seal"], keep_seal)
        .on_delete(keep_approved)
        .action(
            Action::new("ask", "승인 부탁", ask_action)
                .visible_when(field("state").eq(DRAFT).and(is_ready()))
                .groups(&[OWNER]),
        )
        .action(
            Action::new("approve", "승인", approve_action)
                .visible_when(field("state").eq(WAITING).and(is_ready()))
                .groups(&[MANAGER])
                .ask("승인하면 이 예산은 고치거나 지울 수 없습니다. 바꿀 때는 변경을 새로 적습니다. 승인할까요?"),
        )
        .action(
            Action::new("back", "다시 작성", back_action)
                .visible_when(field("state").eq(WAITING))
                .groups(&[OWNER]),
        )
        .permit(OWNER, "crud", job::led_by_me("job_id.user_id"))
        .permit(MANAGER, "crud", Domain::All)
        .restrict("crud", in_my_companies())
        .done()?;
    lines(b)?;
    b.extend(job::MODEL)
        .field("budget_ids", one2many("실행예산", MODEL, "job_id"))
        .action(
            Action::new("plan", "예산 짜기", plan_action)
                .visible_when(
                    field("state")
                        .eq(job::OPEN)
                        .and(field("element_ids").is_set()),
                )
                .groups(&[OWNER]),
        )
        .done()?;
    b.extend(element::MODEL)
        .field("budget_line_ids", one2many("예산", LINE, "element_id"))
        .done()?;
    // As with `job.cost`, no rule of a module from a file reads them.
    b.secret_model(MODEL);
    b.secret_model(LINE);
    Ok(())
}

fn lines(b: &mut Builder) -> Res<()> {
    let own = field("is_leaf")
        .eq(true)
        .and(field("job_id").eq(this("budget_id.job_id")));
    b.model(LINE, "작업별 예산")
        .field(
            "budget_id",
            many2one("실행예산", MODEL).required().on_delete_cascade(),
        )
        .field(
            "element_id",
            many2one("작업", element::MODEL)
                .required()
                .on_delete_restrict()
                .limit_to(own),
        )
        .field(
            "amount",
            money("금액", "currency_id").help(
                "변경이면 늘리거나 줄이는 만큼입니다. 줄일 때는 앞에 -를 붙입니다. 세금은 뺍니다.",
            ),
        )
        .field("note", text("근거"))
        .field("state", related("상태", "budget_id.state").stored())
        .field("turn", related("차수", "budget_id.turn").stored())
        .field(
            "currency_id",
            related("통화", "budget_id.currency_id").stored(),
        )
        .field(
            "before",
            money("앞의 예산", "currency_id")
                .compute(
                    before,
                    &[
                        "state",
                        "turn",
                        "element_id.budget_line_ids.state",
                        "element_id.budget_line_ids.turn",
                        "element_id.budget_line_ids.amount",
                    ],
                )
                .help("이보다 먼저 승인한 예산과 변경을 더한 것입니다."),
        )
        .order("budget_id, id")
        .private_names()
        .constraint(&["amount"], check_size)
        .on_create(line_added)
        .on_change(&["budget_id"], keep_budget)
        .on_change(&["element_id", "amount", "note"], line_changed)
        .on_delete(line_leaves)
        .permit(OWNER, "crud", job::led_by_me("budget_id.job_id.user_id"))
        .permit(MANAGER, "crud", Domain::All)
        .restrict("crud", field("budget_id.company_id").is_in(my_companies()))
        .done()
}

fn total(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let lines = tx.links(MODEL, *id, "line_ids")?;
        let sum = tx.sum(LINE, &lines, "amount")?;
        tx.assign(MODEL, *id, "total", sum)?;
    }
    Ok(())
}

fn label(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let which = match (
            tx.text(MODEL, *id, "state")?.as_str(),
            tx.int(MODEL, *id, "turn")?,
        ) {
            (APPROVED, 0) => "첫 예산".to_string(),
            (APPROVED, turn) => format!("변경 {turn}차"),
            _ => "승인 전 예산".to_string(),
        };
        let job = tx.text(MODEL, *id, "job_id.label")?;
        tx.assign(MODEL, *id, "label", format!("{job} · {which}"))?;
    }
    Ok(())
}

fn before(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_approved = tx.text(LINE, *id, "state")? == APPROVED;
        let turn = tx.int(LINE, *id, "turn")?;
        let mut sum = Dec::ZERO;
        if let Some(element) = tx.link(LINE, *id, "element_id")? {
            for other in tx.links(element::MODEL, element, "budget_line_ids")? {
                let is_earlier = !is_approved || tx.int(LINE, other, "turn")? < turn;
                if is_earlier && tx.text(LINE, other, "state")? == APPROVED {
                    sum = sum.add(tx.dec(LINE, other, "amount")?)?;
                }
            }
        }
        tx.assign(LINE, *id, "before", sum)?;
    }
    Ok(())
}

/// Whether anything is approved for the project of this element. Before that nobody has said what it may cost.
pub(crate) fn is_planned(tx: &mut Tx, job: i64) -> Res<bool> {
    let approved = field("job_id").eq(job).and(field("state").eq(APPROVED));
    Ok(tx.count(MODEL, approved)? > 0)
}

/// What one of the lowest elements may cost, or `None` while its project has no approved budget. An element that no
/// budget names may cost nothing. Runs without the rights of the user, like `cost::figures`.
pub fn of(tx: &mut Tx, element: i64) -> Res<Option<Dec>> {
    tx.sudo(|tx| {
        let job = must(tx.link(element::MODEL, element, "job_id")?, "프로젝트")?;
        if !is_planned(tx, job)? {
            return Ok(None);
        }
        let approved = field("element_id")
            .eq(element)
            .and(field("state").eq(APPROVED));
        let lines = tx.search(LINE, approved)?;
        tx.sum(LINE, &lines, "amount").map(Some)
    })
}

/// Whether a budget says anything about the element. A line without an amount, as `plan` makes them, doesn't.
pub(crate) fn names(tx: &mut Tx, element: i64) -> Res<bool> {
    let own = field("element_id")
        .eq(element)
        .and(field("amount").ne(0).or(field("state").ne(DRAFT)));
    Ok(tx.count(LINE, own)? > 0)
}

/// Opens the budget that is being written, or begins one with a line for each of the lowest elements.
fn plan_action(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let [job] = ids else {
        return Err(refuse("프로젝트 하나를 고르십시오."));
    };
    let open = field("job_id").eq(*job).and(field("state").ne(APPROVED));
    if let Some(open) = tx.find(MODEL, open)? {
        return Ok(Outcome::open(MODEL, open));
    }
    let leaves = field("job_id").eq(*job).and(field("is_leaf").eq(true));
    let mut lines = Vec::new();
    for element in tx.page(element::MODEL, &Query::new(leaves).order("place, id"))? {
        lines.push(Cmd::Create(vals! { "element_id" => element }));
    }
    let made = tx.create(MODEL, vals! { "job_id" => *job, "line_ids" => lines })?;
    Ok(Outcome::open(MODEL, made))
}

fn ask_action(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    for id in ids {
        ask(tx, *id)?;
    }
    Ok(Outcome::Notice("승인을 부탁했습니다.".to_string()))
}

/// Hands the budget to whoever approves it. Lines without an amount go.
pub fn ask(tx: &mut Tx, id: i64) -> Res<()> {
    tx.together(|tx| {
        if tx.text(MODEL, id, "state")? != DRAFT {
            return Err(refuse("작성 중인 예산만 승인을 부탁할 수 있습니다."));
        }
        let mut empty = Vec::new();
        let lines = tx.links(MODEL, id, "line_ids")?;
        for line in &lines {
            if tx.dec(LINE, *line, "amount")?.is_zero() {
                empty.push(*line);
            }
        }
        if empty.len() == lines.len() {
            return Err(refuse("작업별 금액을 적으십시오."));
        }
        tx.delete(LINE, &empty)?;
        check_ready(tx, id)?;
        tx.set(MODEL, id, "state", WAITING)
    })
}

/// What has to hold before somebody approves it, and still when they do.
fn check_ready(tx: &mut Tx, id: i64) -> Res<()> {
    let job = must(tx.link(MODEL, id, "job_id")?, "프로젝트")?;
    if tx.text(job::MODEL, job, "state")? != job::OPEN {
        return Err(refuse(
            "준공한 프로젝트의 예산은 바꿀 수 없습니다. 프로젝트를 다시 여십시오.",
        ));
    }
    if is_planned(tx, job)? && tx.text(MODEL, id, "reason")?.trim().is_empty() {
        return Err(refuse(
            "이미 승인한 예산이 있습니다. '바꾸는 까닭'을 적으십시오.",
        ));
    }
    let mut sums: BTreeMap<i64, Dec> = BTreeMap::new();
    for line in tx.links(MODEL, id, "line_ids")? {
        let element = must(tx.link(LINE, line, "element_id")?, "작업")?;
        let is_fit = tx.flag(element::MODEL, element, "is_leaf")?
            && tx.link(element::MODEL, element, "job_id")? == Some(job);
        if !is_fit {
            return Err(refuse("예산은 이 프로젝트의 맨 아래 작업에만 세웁니다."));
        }
        let sum = sums.entry(element).or_default();
        *sum = sum.add(tx.dec(LINE, line, "amount")?)?;
    }
    for (element, sum) in sums {
        let all = of(tx, element)?.unwrap_or_default().add(sum)?;
        if all.is_negative() {
            let name = tx.text(element::MODEL, element, "name")?;
            return Err(Error::Invalid(format!(
                "'{name}'의 예산이 0보다 작아집니다. 앞의 예산보다 많이 줄일 수 없습니다."
            )));
        }
    }
    Ok(())
}

fn approve_action(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    for id in ids {
        approve(tx, *id)?;
    }
    Ok(Outcome::Notice("승인했습니다.".to_string()))
}

/// Approves a budget in the name of the user, who has to have the right to. From here on it stays as it is.
pub fn approve(tx: &mut Tx, id: i64) -> Res<()> {
    tx.together(|tx| {
        if tx.text(MODEL, id, "state")? != WAITING {
            return Err(refuse("승인을 기다리는 예산만 승인할 수 있습니다."));
        }
        check_ready(tx, id)?;
        let job = tx.link(MODEL, id, "job_id")?;
        let earlier = field("job_id").eq(job).and(field("state").eq(APPROVED));
        let vals = vals! {
            "turn" => tx.count(MODEL, earlier)?,
            "approved_by_id" => tx.uid(),
            "approved_on" => tx.now(),
        };
        tx.write(MODEL, &[id], vals)?;
        tx.sudo(|tx| {
            let seal = fingerprint(tx, id)?;
            tx.write(MODEL, &[id], vals! { "state" => APPROVED, "seal" => seal })
        })
    })
}

fn back_action(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    for id in ids {
        if tx.text(MODEL, *id, "state")? != WAITING {
            return Err(refuse("승인을 기다리는 예산만 되돌릴 수 있습니다."));
        }
        let reason = args.text("reason");
        if !reason.is_empty() {
            tx.post(MODEL, *id, &format!("다시 작성: {reason}"))?;
        }
        tx.set(MODEL, *id, "state", DRAFT)?;
    }
    Ok(Outcome::Done)
}

fn fingerprint(tx: &mut Tx, id: i64) -> Res<String> {
    let mut text = String::new();
    describe(tx, MODEL, id, &HEAD, &mut text)?;
    let mut lines = tx.links(MODEL, id, "line_ids")?;
    lines.sort_unstable();
    for line in lines {
        describe(tx, LINE, line, &LINES, &mut text)?;
    }
    Ok(to_hex(&sha256(text.as_bytes())))
}

/// Every text comes with its length, so that no two budgets are told alike.
fn describe(tx: &mut Tx, model: &str, id: i64, names: &[&str], out: &mut String) -> Res<()> {
    out.push_str(&id.to_string());
    for name in names {
        let value = match tx.get(model, id, name)? {
            Value::Null => String::new(),
            Value::Int(value) => value.to_string(),
            Value::Dec(value) => value.to_string(),
            Value::Text(value) => value,
            Value::DateTime(value) => value.to_string(),
            Value::Ref(value) => value.to_string(),
            _ => return Err(Error::Bug(format!("{model}.{name} can't be sealed"))),
        };
        out.push_str(&format!("|{name}:{}={value}", value.len()));
    }
    out.push('\n');
    Ok(())
}

fn fixed() -> Error {
    refuse(
        "승인한 예산은 고치거나 지울 수 없습니다. 바꾸려면 프로젝트에서 '예산 바꾸기'로 변경을 새로 적으십시오.",
    )
}

/// Holds whoever changes it, and the check of all data asks again.
fn check_seal(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let seal = tx.text(MODEL, *id, "seal")?;
        let is_approved = tx.text(MODEL, *id, "state")? == APPROVED;
        if is_approved != !seal.is_empty() || is_approved && fingerprint(tx, *id)? != seal {
            return Err(fixed());
        }
    }
    Ok(())
}

/// Without this an approved budget could become a draft by losing its seal at the same time.
fn keep_seal(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(MODEL, *id, "seal")?.is_empty() {
            return Err(fixed());
        }
    }
    Ok(())
}

fn keep_job(_: &mut Tx, _: &[i64]) -> Res<()> {
    Err(refuse("예산을 다른 프로젝트로 옮길 수 없습니다."))
}

/// Nobody approves something other than what they were asked for.
fn keep_waiting(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        check_draft(tx, *id)?;
    }
    Ok(())
}

fn check_draft(tx: &mut Tx, id: i64) -> Res<()> {
    // A program may write a budget and ask for its approval at once.
    if tx.is_new(MODEL, id)? {
        return Ok(());
    }
    match tx.text(MODEL, id, "state")?.as_str() {
        DRAFT => Ok(()),
        WAITING => Err(refuse(
            "승인을 기다리는 예산은 고칠 수 없습니다. '다시 작성'을 먼저 누르십시오.",
        )),
        _ => Err(fixed()),
    }
}

fn keep_approved(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(MODEL, *id, "state")? == APPROVED {
            return Err(fixed());
        }
    }
    Ok(())
}

fn line_added(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    line_changed(tx, ids)
}

/// The hook sees only where a line has come to, and not the budget that has lost it.
fn keep_budget(_: &mut Tx, _: &[i64]) -> Res<()> {
    Err(refuse("예산의 줄을 다른 예산으로 옮길 수 없습니다."))
}

fn line_changed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if let Some(budget) = tx.link(LINE, *id, "budget_id")? {
            check_draft(tx, budget)?;
        }
    }
    Ok(())
}

fn line_leaves(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(LINE, *id, "budget_id.state")? == APPROVED {
            return Err(fixed());
        }
    }
    line_changed(tx, ids)
}

fn check_size(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        limit::check(tx, LINE, *id, &[("amount", "금액")])?;
    }
    Ok(())
}

//! What the customer is asked to pay for the work so far. A turn says for each line of the contract how far the work has
//! come, and claims what is more than was invoiced before. The customer agrees to that or to less, and the invoice is
//! made of what they have agreed to. So all turns together never come to more or less than the contract, however it is
//! split. The down payment goes off in step with the work, and what the customer holds back is a part of each invoice.

mod figures;
mod lines;
mod steps;

pub use lines::MODEL as LINE;
pub use steps::{accept, ask, back, bill, open, release};

use crate::axis::{self, OF, SALE_LINE};
use crate::{MANAGER, OWNER, job, refuse};
use app_account::entry;
use app_base::currency;
use app_sale::order;
use mbase::{Dec, Error, Res};
use mkernel::*;

pub const MODEL: &str = "job.claim";
pub const DRAFT: &str = "draft";
pub const ASKED: &str = "asked";
pub const ACCEPTED: &str = "accepted";
/// How much of the work the customer holds back, by the contract.
pub const HELD: &str = "held_percent";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    let states = [
        (DRAFT, "작성 중"),
        (ASKED, "청구함"),
        (ACCEPTED, "인정받음"),
    ];
    let sum = |label: &str| money(label, "currency_id").stored();
    let model = b
        .model(MODEL, "기성 청구")
        .field(
            "job_id",
            many2one("프로젝트", job::MODEL)
                .required()
                .on_delete_cascade(),
        )
        .field(
            "order_id",
            many2one("계약", order::MODEL)
                .required()
                .on_delete_restrict()
                .help("이 프로젝트의 작업이 적힌 판매 주문입니다."),
        )
        .field(
            "turn",
            integer("차수")
                .readonly()
                .no_copy()
                .help("계약마다 몇 번째 청구인지입니다. 청구할 때 정해집니다."),
        )
        .field(
            "date",
            date("청구일")
                .required()
                .default(today())
                .no_copy()
                .indexed()
                .help("앞날을 적어 두면 그날 '오늘' 화면에 나옵니다."),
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
            HELD,
            decimal("유보율(%)")
                .digits(2)
                .help("고객이 하자 기간이 끝날 때까지 남겨 두는 비율입니다. 기성 금액(세금 제외)에서 셈합니다."),
        )
        .field(
            "invoice_id",
            many2one("송장", entry::MODEL).readonly().no_copy(),
        )
        .field("line_ids", one2many("계약 품목", LINE, "claim_id"))
        .field("note", multiline("고객이 인정한 근거와 메모"))
        .field("company_id", related("회사", "job_id.company_id").stored())
        .field(
            "currency_id",
            many2one("통화", currency::MODEL)
                .compute(figures::currency, &["order_id.currency_id"])
                .stored(),
        )
        .field("contract", sum("계약 금액"))
        .field("before", sum("앞에서 청구"))
        .field("upto", sum("이번까지 누계"))
        .field("claimed", sum("이번 기성"))
        .field(
            "agreed",
            sum("인정받은 기성").help("고객이 인정한 금액입니다. 송장은 이 금액으로 만듭니다."),
        )
        .field(
            "percent",
            decimal("누계(%)").digits(2).stored(),
        )
        .compute(
            &["contract", "before", "upto", "claimed", "agreed", "percent"],
            figures::sums,
            &[
                "line_ids.contract",
                "line_ids.before",
                "line_ids.upto",
                "line_ids.claimed",
                "line_ids.agreed",
            ],
        );
    figures::register(model)
        .field(
            "label",
            text("기성 청구")
                .compute(label, &["job_id.label", "state", "turn"])
                .stored(),
        )
        .title("label")
        .order("job_id desc, turn desc, id desc")
        .search_by(&["label"])
        .logged()
        .private_names()
        .constraint(&[HELD], check_percent)
        .on_create(added)
        .on_change(&["job_id", "order_id"], keep_place)
        .on_change(&[HELD], keep_billed)
        .on_delete(keep_asked)
        .action(
            Action::new("ask", "청구", steps::ask_action)
                .visible_when(field("state").eq(DRAFT))
                .groups(&[OWNER]),
        )
        .action(
            Action::new("accept", "인정받음", steps::accept_action)
                .visible_when(field("state").eq(ASKED))
                .groups(&[OWNER])
                .ask("인정받은 금액으로 송장 초안을 만듭니다. 그 뒤로는 이 청구를 고칠 수 없습니다. 만들까요?"),
        )
        .action(
            Action::new("bill", "송장 다시 만들기", steps::bill_action)
                .visible_when(
                    field("state")
                        .eq(ACCEPTED)
                        .and(field("invoice_state").eq(figures::NONE)),
                )
                .groups(&[OWNER]),
        )
        .action(
            Action::new("back", "다시 작성", steps::back_action)
                .visible_when(
                    field("state").eq(ASKED).or(field("state")
                        .eq(ACCEPTED)
                        .and(field("invoice_state").eq(figures::NONE))),
                )
                .groups(&[OWNER]),
        )
        .permit(OWNER, "cru", job::led_by_me("job_id.user_id"))
        .permit(MANAGER, "cru", Domain::All)
        .permit(
            OWNER,
            "d",
            job::led_by_me("job_id.user_id").and(field("state").eq(DRAFT)),
        )
        .permit(MANAGER, "d", field("state").eq(DRAFT))
        .restrict("crud", in_my_companies())
        .done()?;
    lines::register(b)?;
    b.extend(job::MODEL)
        .field("claim_ids", one2many("기성 청구", MODEL, "job_id"))
        .field(
            HELD,
            decimal("하자 유보율(%)")
                .digits(2)
                .groups(&[OWNER])
                .help("고객이 기성마다 남겨 두었다가 하자 기간이 끝나면 주는 비율입니다. 새 기성 청구가 이것으로 시작합니다."),
        )
        .constraint(&[HELD], check_job_percent)
        .action(
            Action::new("claim", "기성 청구", steps::open_action).groups(&[OWNER]),
        )
        .action(
            Action::new("release", "유보금 기한 정하기", steps::release_action)
                .visible_when(field("claim_ids.held_open").gt(0))
                .groups(&[OWNER]),
        )
        .done()?;
    // Whoever is in charge has to see the contract that they claim by.
    let led = || field("line_ids").any(job::led_by_me("job_element_id.job_id.user_id"));
    b.extend(order::MODEL)
        .permit(OWNER, "r", led().and(in_my_companies()))
        .permit(
            MANAGER,
            "r",
            field("line_ids")
                .any(field(OF).is_set())
                .and(in_my_companies()),
        )
        .done()?;
    b.extend(SALE_LINE)
        .permit(OWNER, "r", axis::led())
        .permit(MANAGER, "r", axis::any())
        .done()?;
    // As with `job.cost`, no rule of a module from a file reads them.
    b.secret_model(MODEL);
    b.secret_model(LINE);
    Ok(())
}

fn label(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let which = match tx.int(MODEL, *id, "turn")? {
            0 => "작성 중인 기성".to_string(),
            turn => format!("{turn}차 기성"),
        };
        let job = tx.text(MODEL, *id, "job_id.label")?;
        tx.assign(MODEL, *id, "label", format!("{job} · {which}"))?;
    }
    Ok(())
}

fn check_percent(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    within(tx, MODEL, ids)
}

fn check_job_percent(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    within(tx, job::MODEL, ids)
}

fn within(tx: &mut Tx, model: &str, ids: &[i64]) -> Res<()> {
    for id in ids {
        let percent = tx.dec(model, *id, HELD)?;
        if percent.is_negative() || percent >= Dec::from(100) {
            return Err(refuse("'유보율(%)'은 0 이상 100 미만입니다."));
        }
    }
    Ok(())
}

/// A new turn begins when the one before has its invoice, so that each knows what came before it.
fn added(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let order = tx.link(MODEL, *id, "order_id")?;
        if let Some(other) = steps::unfinished(tx, order, Some(*id))? {
            let label = tx.text(MODEL, other, "label")?;
            return Err(Error::Invalid(format!(
                "아직 송장이 없는 기성 청구가 있습니다({label}). 그것을 마치거나 지운 뒤 새로 만드십시오."
            )));
        }
        lines::refresh(tx, *id)?;
        if tx.links(MODEL, *id, "line_ids")?.is_empty() {
            return Err(steps::nothing_to_claim());
        }
    }
    Ok(())
}

fn keep_place(_: &mut Tx, _: &[i64]) -> Res<()> {
    Err(refuse(
        "기성 청구를 다른 프로젝트나 계약으로 옮길 수 없습니다.",
    ))
}

fn keep_billed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(MODEL, *id, "state")? == ACCEPTED {
            return Err(fixed());
        }
    }
    Ok(())
}

fn keep_asked(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(MODEL, *id, "state")? != DRAFT {
            return Err(refuse(
                "이미 청구한 기성은 지울 수 없습니다. '다시 작성'을 먼저 누르십시오.",
            ));
        }
    }
    Ok(())
}

fn fixed() -> Error {
    refuse("인정받은 기성은 고칠 수 없습니다. 송장을 취소하고 '다시 작성'을 누르십시오.")
}

//! An order that costs more than the budget of an element leaves: one that waits for an approval, or one that was given
//! and has to be known. Only those who see the costs of the project see it.

use crate::{MANAGER, OWNER, control, element, job, refuse};
use app_base::{company, partner};
use app_purchase::order;
use mbase::{Dec, Res};
use mkernel::*;

pub const MODEL: &str = "job.overrun";
pub const ASKED: &str = "asked";
pub const APPROVED: &str = "approved";
pub const REJECTED: &str = "rejected";
/// Ordered all the same, since the company only wants to be told.
pub const NOTED: &str = "noted";
pub const SEEN: &str = "seen";
pub const DROPPED: &str = "dropped";

/// Without tax and in the currency of the company.
pub(crate) struct Over {
    pub order: i64,
    pub element: i64,
    /// What the order comes to for the element.
    pub amount: Dec,
    pub budget: Dec,
    /// By how much everything together exceeds the budget.
    pub over: Dec,
}

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    let states = [
        (ASKED, "승인 기다림"),
        (APPROVED, "승인"),
        (REJECTED, "반려"),
        (NOTED, "알림"),
        (SEEN, "확인함"),
        (DROPPED, "거둠"),
    ];
    let user = |label: &str| many2one(label, "res.users").on_delete_restrict().readonly();
    let amount = |label: &str| money(label, "currency_id").readonly();
    b.model(MODEL, "예산을 넘는 발주")
        .field(
            "element_id",
            many2one("작업", element::MODEL)
                .required()
                .readonly()
                .on_delete_cascade(),
        )
        .field(
            "order_id",
            many2one("발주", order::MODEL)
                .required()
                .readonly()
                .on_delete_cascade(),
        )
        .field("job_id", related("프로젝트", "element_id.job_id").stored())
        .field(
            "partner_id",
            many2one("공급처", partner::MODEL)
                .compute(vendor, &["order_id.partner_id"])
                .stored(),
        )
        .field(
            "company_id",
            many2one("회사", company::MODEL)
                .compute(company_of, &["element_id.job_id.company_id"])
                .stored(),
        )
        .field("currency_id", related("통화", "company_id.currency_id").stored())
        .field(
            "state",
            choice("상태", &states)
                .required()
                .readonly()
                .tracked()
                .indexed(),
        )
        .field("amount", amount("이번 발주"))
        .field("budget", amount("예산"))
        .field(
            "over",
            amount("넘는 금액")
                .help("이 발주까지 더한 약정, 확보한 자재, 실적에서 예산을 뺀 것입니다. 발주하거나 부탁한 때의 금액입니다."),
        )
        .field("asked_by_id", user("발주하는 사람"))
        .field("asked_on", datetime("때").readonly())
        .field("decided_by_id", user("정한 사람"))
        .field("decided_on", datetime("정한 때").readonly())
        .field("reason", text("반려하는 까닭").readonly())
        .field(
            "label",
            text("발주와 작업")
                .compute(label, &["order_id.name", "element_id.name"])
                .stored(),
        )
        .title("label")
        .order("id desc")
        .search_by(&["label", "job_id.label", "partner_id.label"])
        .logged()
        .private_names()
        .action(
            Action::new("approve", "승인", approve_action)
                .visible_when(field("state").eq(ASKED))
                .groups(&[MANAGER]),
        )
        .action(
            Action::new("reject", "반려", reject_action)
                .visible_when(field("state").eq(ASKED))
                .groups(&[MANAGER]),
        )
        .action(
            Action::new("see", "확인", see_action)
                .visible_when(field("state").eq(NOTED))
                .groups(&[OWNER]),
        )
        .permit(OWNER, "ru", job::led_by_me("job_id.user_id"))
        .permit(MANAGER, "ru", Domain::All)
        .restrict("crud", in_my_companies())
        .done()?;
    b.secret_model(MODEL);
    Ok(())
}

fn vendor(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let vendor = tx.link(MODEL, *id, "order_id.partner_id")?;
        tx.assign(MODEL, *id, "partner_id", vendor)?;
    }
    Ok(())
}

fn company_of(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let company = tx.link(MODEL, *id, "element_id.job_id.company_id")?;
        tx.assign(MODEL, *id, "company_id", company)?;
    }
    Ok(())
}

fn label(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let order = tx.text(MODEL, *id, "order_id.name")?;
        let element = tx.text(MODEL, *id, "element_id.name")?;
        tx.assign(MODEL, *id, "label", format!("{order} · {element}"))?;
    }
    Ok(())
}

pub(crate) fn create(tx: &mut Tx, found: &Over, state: &str) -> Res<i64> {
    let vals = vals! {
        "order_id" => found.order,
        "element_id" => found.element,
        "amount" => found.amount,
        "budget" => found.budget,
        "over" => found.over,
        "state" => state,
        "asked_by_id" => tx.uid(),
        "asked_on" => tx.now(),
    };
    tx.create(MODEL, vals)
}

/// Whether somebody has approved that this order exceeds the budget by as much.
pub(crate) fn is_approved(tx: &mut Tx, found: &Over) -> Res<bool> {
    let own = field("order_id")
        .eq(found.order)
        .and(field("element_id").eq(found.element))
        .and(field("state").eq(APPROVED));
    for id in tx.search(MODEL, own)? {
        if tx.dec(MODEL, id, "over")? >= found.over {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Nobody has to decide about the order any more. With `all`, what was approved doesn't hold any more either.
pub(crate) fn drop_of(tx: &mut Tx, order: i64, all: bool) -> Res<()> {
    let states = if all {
        vec![ASKED.to_string(), NOTED.to_string(), APPROVED.to_string()]
    } else {
        vec![ASKED.to_string()]
    };
    let own = field("order_id")
        .eq(order)
        .and(field("state").is_in(states));
    let own = tx.search(MODEL, own)?;
    tx.write(MODEL, &own, vals! { "state" => DROPPED })
}

fn decide(tx: &mut Tx, id: i64, from: &str, to: &str) -> Res<()> {
    if tx.text(MODEL, id, "state")? != from {
        return Err(refuse("이미 정했거나 거둔 것입니다."));
    }
    let vals = vals! {
        "state" => to,
        "decided_by_id" => tx.uid(),
        "decided_on" => tx.now(),
    };
    tx.write(MODEL, &[id], vals)
}

/// Tells whoever orders, once everything about the order is decided. They may see the order and not this.
fn answer(tx: &mut Tx, id: i64) -> Res<()> {
    tx.sudo(|tx| {
        let Some(order) = tx.link(MODEL, id, "order_id")? else {
            return Ok(());
        };
        let of = |state: &str| field("order_id").eq(order).and(field("state").eq(state));
        if tx.count(MODEL, of(ASKED))? > 0 {
            return Ok(());
        }
        let standing = tx.text(MODEL, id, "state")?;
        control::stand(tx, order, Some(&standing))
    })
}

fn approve_action(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    for id in ids {
        decide(tx, *id, ASKED, APPROVED)?;
        answer(tx, *id)?;
    }
    Ok(Outcome::Notice("승인했습니다.".to_string()))
}

/// One element that isn't approved is enough to stop the order, so the others are not asked about any more.
fn reject_action(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let reason = args.text("reason");
    if reason.is_empty() {
        return Err(refuse("'반려하는 까닭'을 적으십시오."));
    }
    for id in ids {
        decide(tx, *id, ASKED, REJECTED)?;
        tx.set(MODEL, *id, "reason", reason.as_str())?;
        tx.sudo(|tx| {
            let Some(order) = tx.link(MODEL, *id, "order_id")? else {
                return Ok(());
            };
            drop_of(tx, order, false)?;
            tx.post(order::MODEL, order, &format!("예산 초과 반려: {reason}"))?;
            Ok(())
        })?;
        answer(tx, *id)?;
    }
    Ok(Outcome::Notice("반려했습니다.".to_string()))
}

fn see_action(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    for id in ids {
        decide(tx, *id, NOTED, SEEN)?;
    }
    Ok(Outcome::Done)
}

//! One line of the contract in one turn.

use super::{ACCEPTED, ASKED, DRAFT, HELD, MODEL as CLAIM, fixed};
use crate::axis::{OF, SALE_LINE};
use crate::{MANAGER, OWNER, element, forecast, job, must, progress, refuse};
use app_base::{currency, limit};
use app_sale::{line, order};
use mbase::{Dec, Error, Res};
use mcalc::money;
use mkernel::*;
use std::collections::BTreeMap;

pub const MODEL: &str = "job.claim.line";

pub(super) fn register(b: &mut Builder) -> Res<()> {
    let amount = |label: &str| money(label, "currency_id");
    b.model(MODEL, "기성 청구의 품목")
        .field(
            "claim_id",
            many2one("기성 청구", CLAIM).required().on_delete_cascade(),
        )
        .field(
            "sale_line_id",
            many2one("계약 품목", SALE_LINE)
                .required()
                .readonly()
                .on_delete_cascade(),
        )
        .field(
            "element_id",
            many2one("작업", element::MODEL)
                .readonly()
                .on_delete_restrict(),
        )
        .field("name", text("계약 품목").readonly())
        .field(
            "contract",
            amount("계약 금액").readonly().help("세금을 뺀 금액입니다."),
        )
        .field(
            "before",
            amount("앞에서 청구")
                .readonly()
                .help("이 계약에서 이미 송장으로 만든 금액입니다."),
        )
        .field(
            "percent",
            decimal("누계(%)")
                .digits(2)
                .help("이번까지 일이 얼마나 되었는지입니다. 이번 것만 적지 않고 처음부터 더해 적습니다."),
        )
        .field(
            "upto",
            amount("이번까지 누계")
                .compute(upto, &["percent", "contract", "before"])
                .stored()
                .editable(),
        )
        .field(
            "claimed",
            amount("이번 기성")
                .compute(claimed, &["upto", "before"])
                .stored(),
        )
        .field(
            "agreed",
            amount("인정받은 기성")
                .compute(agreed, &["claimed"])
                .stored()
                .editable()
                .help("고객이 다르게 인정하면 고칩니다. 덜 인정받은 금액은 다음 차례에 다시 청구합니다."),
        )
        .field("state", related("상태", "claim_id.state").stored())
        .field("currency_id", related("통화", "claim_id.currency_id").stored())
        .order("claim_id, id")
        .private_names()
        .unique(
            &["claim_id", "sale_line_id"],
            "같은 계약 품목이 두 번 있습니다.",
        )
        .onchange(&["upto"], typed)
        .constraint(&["contract", "before", "upto", "agreed"], check)
        .on_create(added)
        .on_change(&["claim_id", "sale_line_id"], keep_place)
        .on_change(&["percent", "upto", "contract", "before"], keep_asked)
        .on_change(&["agreed"], keep_accepted)
        .on_delete(leaves)
        .permit(OWNER, "crud", job::led_by_me("claim_id.job_id.user_id"))
        .permit(MANAGER, "crud", Domain::All)
        .restrict("crud", field("claim_id.company_id").is_in(my_companies()))
        .done()
}

/// How much of the contract an amount is, in percent.
pub(super) fn share(amount: Dec, contract: Dec) -> Res<Dec> {
    if contract.is_zero() {
        return Ok(Dec::ZERO);
    }
    let percent = amount.mul_div(Dec::from(100), contract)?;
    money::round(percent, Dec::parse("0.01")?)
}

/// The percent has two digits, and what was invoiced before may lie between them. It is never undone by that.
fn upto(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let contract = tx.dec(MODEL, *id, "contract")?;
        let before = tx.dec(MODEL, *id, "before")?;
        let percent = tx.dec(MODEL, *id, "percent")?;
        let amount = if percent == share(before, contract)? && percent != Dec::from(100) {
            before
        } else {
            let step = match tx.link(MODEL, *id, "currency_id")? {
                Some(currency) => tx.sudo(|tx| currency::step(tx, currency))?,
                None => Dec::ONE,
            };
            money::percent_of(contract, percent, step)?
        };
        tx.assign(MODEL, *id, "upto", amount)?;
    }
    Ok(())
}

fn claimed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let upto = tx.dec(MODEL, *id, "upto")?;
        let amount = upto.sub(tx.dec(MODEL, *id, "before")?)?;
        tx.assign(MODEL, *id, "claimed", amount)?;
    }
    Ok(())
}

fn agreed(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let amount = tx.dec(MODEL, *id, "claimed")?;
        tx.assign(MODEL, *id, "agreed", amount)?;
    }
    Ok(())
}

/// Somebody has written the amount and not the percent, which then says what the amount comes to.
fn typed(tx: &mut Tx, id: i64) -> Res<()> {
    let amount = tx.dec(MODEL, id, "upto")?;
    let percent = share(amount, tx.dec(MODEL, id, "contract")?)?;
    if percent != tx.dec(MODEL, id, "percent")? {
        tx.write(
            MODEL,
            &[id],
            vals! { "percent" => percent, "upto" => amount },
        )?;
    }
    Ok(())
}

/// Between nothing and what is left of the line. A line that lowers the price is below zero, and so are its turns.
fn check(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        limit::check(
            tx,
            MODEL,
            *id,
            &[("upto", "이번까지 누계"), ("agreed", "인정받은 기성")],
        )?;
        let before = tx.dec(MODEL, *id, "before")?;
        let rest = tx.dec(MODEL, *id, "contract")?.sub(before)?;
        let claimed = tx.dec(MODEL, *id, "upto")?.sub(before)?;
        for amount in [claimed, tx.dec(MODEL, *id, "agreed")?] {
            if amount < rest.min(Dec::ZERO) || amount > rest.max(Dec::ZERO) {
                let name = tx.text(MODEL, *id, "name")?;
                return Err(Error::Invalid(format!(
                    "'{name}'은(는) 이번에 {}까지 청구할 수 있습니다. 누계는 앞에서 청구한 것보다 작거나 계약 금액보다 클 수 없습니다.",
                    rest.grouped(money::digits(rest))
                )));
            }
        }
    }
    Ok(())
}

fn added(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let claim = must(tx.link(MODEL, *id, "claim_id")?, "기성 청구")?;
        check_state(tx, claim, DRAFT)?;
        let own = must(tx.link(MODEL, *id, "sale_line_id")?, "계약 품목")?;
        if !tx.sudo(|tx| wanted(tx, claim))?.contains_key(&own) {
            return Err(refuse(
                "이 프로젝트의 작업이 적히고 금액으로 청구하는 계약 품목만 넣을 수 있습니다.",
            ));
        }
    }
    Ok(())
}

fn keep_place(_: &mut Tx, _: &[i64]) -> Res<()> {
    Err(refuse("기성 청구의 줄을 옮길 수 없습니다."))
}

/// Before that state nobody counts on the amounts.
fn check_state(tx: &mut Tx, claim: i64, last: &str) -> Res<()> {
    // A program may write a claim and hand it over at once.
    if tx.is_new(CLAIM, claim)? {
        return Ok(());
    }
    match tx.text(CLAIM, claim, "state")?.as_str() {
        DRAFT => Ok(()),
        ASKED if last == ASKED => Ok(()),
        ACCEPTED => Err(fixed()),
        _ => Err(refuse(
            "이미 청구한 기성입니다. 고객이 다르게 인정했으면 '인정받은 기성'을 고치고, 청구가 틀렸으면 '다시 작성'을 누르십시오.",
        )),
    }
}

fn keep(tx: &mut Tx, ids: &[i64], last: &str) -> Res<()> {
    for id in ids {
        if let Some(claim) = tx.link(MODEL, *id, "claim_id")? {
            check_state(tx, claim, last)?;
        }
    }
    Ok(())
}

fn keep_asked(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    keep(tx, ids, DRAFT)
}

fn keep_accepted(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    keep(tx, ids, ASKED)
}

fn leaves(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    keep(tx, ids, DRAFT)
}

/// The lines of the contract that a turn has, each with what it comes to and what is invoiced of it.
pub(super) fn wanted(tx: &mut Tx, claim: i64) -> Res<BTreeMap<i64, (Dec, Dec)>> {
    let job = must(tx.link(CLAIM, claim, "job_id")?, "프로젝트")?;
    let order = must(tx.link(CLAIM, claim, "order_id")?, "계약")?;
    of_order(tx, job, order)
}

pub(super) fn of_order(tx: &mut Tx, job: i64, order: i64) -> Res<BTreeMap<i64, (Dec, Dec)>> {
    let mut found = BTreeMap::new();
    let is_ready = tx.text(order::MODEL, order, "state")? == "confirmed"
        && !tx.flag(order::MODEL, order, "is_closed")?
        && tx.link(order::MODEL, order, "company_id")? == tx.link(job::MODEL, job, "company_id")?;
    if !is_ready {
        return Ok(found);
    }
    for id in tx.links(order::MODEL, order, "line_ids")? {
        let is_own = tx.link(line::MODEL, id, &format!("{OF}.job_id"))? == Some(job);
        if is_own && line::is_by_amount(tx, id)? {
            let before = tx.dec(line::MODEL, id, "invoiced_amount")?;
            let whole = before.add(tx.dec(line::MODEL, id, "open_amount")?)?;
            found.insert(id, (whole, before));
        }
    }
    Ok(found)
}

/// Takes over what the contract and its invoices say now. Whether that was something else than the turn has said.
pub(super) fn refresh(tx: &mut Tx, claim: i64) -> Res<bool> {
    let wanted = tx.sudo(|tx| wanted(tx, claim))?;
    let mut has_changed = false;
    let mut known = BTreeMap::new();
    for id in tx.links(CLAIM, claim, "line_ids")? {
        let own = tx.link(MODEL, id, "sale_line_id")?;
        match own.filter(|own| wanted.contains_key(own)) {
            Some(own) => {
                known.insert(own, id);
            }
            None => {
                tx.delete(MODEL, &[id])?;
                has_changed = true;
            }
        }
    }
    for (own, (contract, before)) in wanted {
        let least = share(before, contract)?;
        let Some(id) = known.get(&own).copied() else {
            let (name, element) = tx.sudo(|tx| {
                let mut name = tx.text(line::MODEL, own, "name")?;
                if name.is_empty() {
                    name = tx.text(line::MODEL, own, "product_id.full_name")?;
                }
                Ok((name, tx.link(line::MODEL, own, OF)?))
            })?;
            let percent = tx.sudo(|tx| done(tx, element))?;
            let vals = vals! {
                "claim_id" => claim,
                "sale_line_id" => own,
                "element_id" => element,
                "name" => name,
                "contract" => contract,
                "before" => before,
                "percent" => percent.max(least),
            };
            tx.create(MODEL, vals)?;
            has_changed = true;
            continue;
        };
        let is_same =
            tx.dec(MODEL, id, "contract")? == contract && tx.dec(MODEL, id, "before")? == before;
        if !is_same {
            let percent = tx.dec(MODEL, id, "percent")?.max(least);
            let vals = vals! { "contract" => contract, "before" => before, "percent" => percent };
            tx.write(MODEL, &[id], vals)?;
            has_changed = true;
        }
    }
    Ok(has_changed)
}

/// How far the work is that a line of the contract pays for, to start with. If the whole contract stands on one element,
/// it pays for all of the project.
fn done(tx: &mut Tx, element: Option<i64>) -> Res<Dec> {
    let Some(element) = element else {
        return Ok(Dec::ZERO);
    };
    let job = must(tx.link(element::MODEL, element, "job_id")?, "프로젝트")?;
    let others = field("order_id.state")
        .eq("confirmed")
        .and(field(OF).ne(element))
        .and(field(&format!("{OF}.job_id")).eq(job));
    let whole = if tx.count(SALE_LINE, others)? == 0 {
        forecast::percent_of_job(tx, job)?
    } else {
        None
    };
    match whole {
        Some(percent) => Ok(percent),
        None => Ok(progress::standing(tx, element, None)?.percent),
    }
}

/// What the invoice of the turn is made of: what is agreed to, or claimed as long as nobody has.
pub(super) fn wants(tx: &mut Tx, claim: i64) -> Res<Vec<(i64, Dec)>> {
    let mut found = Vec::new();
    for id in tx.links(CLAIM, claim, "line_ids")? {
        let amount = tx.dec(MODEL, id, "agreed")?;
        if let Some(own) = tx
            .link(MODEL, id, "sale_line_id")?
            .filter(|_| !amount.is_zero())
        {
            found.push((own, amount));
        }
    }
    Ok(found)
}

/// What the customer holds back of this turn: their part of all that is invoiced with it, without what they already
/// hold. An invoice that was given back as a whole holds nothing.
pub(super) fn to_hold(tx: &mut Tx, claim: i64) -> Res<Dec> {
    let percent = tx.dec(CLAIM, claim, HELD)?;
    let mut upto = Dec::ZERO;
    for id in tx.links(CLAIM, claim, "line_ids")? {
        let own = must(tx.link(MODEL, id, "sale_line_id")?, "계약 품목")?;
        upto = upto
            .add(tx.dec(line::MODEL, own, "invoiced_amount")?)?
            .add(tx.dec(MODEL, id, "agreed")?)?;
    }
    let mut held = Dec::ZERO;
    let others = field("order_id")
        .eq(tx.link(CLAIM, claim, "order_id")?)
        .and(field("job_id").eq(tx.link(CLAIM, claim, "job_id")?))
        .and(field("id").ne(claim));
    for other in tx.search(CLAIM, others)? {
        let is_live = tx.link(CLAIM, other, "invoice_id")?.is_some()
            && tx.text(CLAIM, other, "invoice_id.state")? != "cancelled"
            && tx.text(CLAIM, other, "invoice_id.payment_state")? != "reversed";
        if is_live {
            held = held.add(tx.dec(CLAIM, other, "invoice_id.held")?)?;
        }
    }
    let step = match tx.link(CLAIM, claim, "currency_id")? {
        Some(currency) => currency::step(tx, currency)?,
        None => Dec::ONE,
    };
    money::percent_of(upto, percent, step)?
        .sub(held)
        .map(|rest| rest.max(Dec::ZERO))
}

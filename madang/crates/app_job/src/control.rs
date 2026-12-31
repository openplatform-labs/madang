//! What happens when an order costs more than the budget of an element leaves. It hangs on the state of the order and on
//! what its lines come to, not on a button, so it holds for whatever confirms an order. Whoever orders learns that the
//! budget is exceeded, and never by how much.

use crate::axis::OF;
use crate::{budget, cost, element, overrun, refuse};
use app_base::company;
use app_purchase::{line, order};
use mbase::{Dec, Error, Res};
use mkernel::*;
use std::collections::{BTreeMap, BTreeSet};

/// The field of `res.company` with what to do, and its answers.
pub const RULE: &str = "job_budget_rule";
pub const TELL: &str = "tell";
pub const APPROVE: &str = "approve";
pub const BLOCK: &str = "block";

/// The field of `purchase.order` that tells whoever orders where it stands.
pub const STANDING: &str = "job_budget_state";

/// What a line came to for its element when it was let through the last time. Only what is more than this is asked about,
/// so an order can always become smaller. Nobody sees them.
const PASSED: &str = "job_passed";
const PASSED_FOR: &str = "job_passed_id";

pub(crate) fn register(b: &mut Builder) -> Res<()> {
    let rules = [(TELL, "알리기"), (APPROVE, "승인받기"), (BLOCK, "막기")];
    b.extend(company::MODEL)
        .field(
            RULE,
            choice("예산을 넘는 발주", &rules)
                .default(TELL)
                .required()
                .tracked()
                .help("프로젝트 작업의 실행예산을 넘는 발주를 어떻게 할지입니다. 알리기는 발주하고 책임자의 '오늘'에 올립니다. 승인받기는 수주 프로젝트 관리 권한이 있는 사람이 승인해야 발주합니다. 막기는 예산을 바꾸기 전에는 발주하지 못합니다."),
        )
        .done()?;
    let standings = [
        ("asked", "예산 승인 기다림"),
        ("approved", "예산 초과 승인"),
        ("rejected", "예산 초과 반려"),
        ("over", "예산 넘음"),
    ];
    b.extend(order::MODEL)
        .field(
            STANDING,
            choice("프로젝트 예산", &standings)
                .readonly()
                .no_copy()
                .tracked(),
        )
        .on_create(orders_moved)
        .on_change(&["state"], orders_moved)
        .action(
            Action::new("ask_budget", "예산 승인 부탁", ask_action)
                .visible_when(
                    field("state")
                        .is_in(["draft", "sent", "to_approve"])
                        .and(field("line_ids.job_element_id").is_set())
                        .and(field("company_id.job_budget_rule").eq(APPROVE)),
                )
                .groups(&[app_purchase::USER]),
        )
        .done()?;
    b.extend(line::MODEL)
        .field(
            PASSED,
            money("예산을 물은 금액", "company_currency_id")
                .readonly()
                .no_copy()
                .groups(&[]),
        )
        .field(
            PASSED_FOR,
            many2one("예산을 물은 작업", element::MODEL)
                .on_delete_set_null()
                .readonly()
                .no_copy()
                .groups(&[]),
        )
        .on_create(lines_moved)
        .on_change(&[OF, "book_untaxed"], lines_moved)
        .done()
}

/// Orders from before there were budgets count as let through.
pub(crate) fn seed(tx: &mut Tx) -> Res<()> {
    tx.seed_once("job.passed", pass_all)?;
    Ok(())
}

fn pass_all(tx: &mut Tx) -> Res<()> {
    let ordered = field(OF).is_set().and(field("state").eq("confirmed"));
    for id in tx.search(line::MODEL, ordered)? {
        pass(tx, id)?;
    }
    Ok(())
}

/// The lines of an order that are for an element, with that element.
fn lines_of(tx: &mut Tx, order: i64) -> Res<Vec<(i64, i64)>> {
    let mut found = Vec::new();
    for id in tx.links(order::MODEL, order, "line_ids")? {
        if let Some(element) = tx.link(line::MODEL, id, OF)? {
            found.push((id, element));
        }
    }
    Ok(found)
}

fn pass(tx: &mut Tx, id: i64) -> Res<()> {
    let element = tx.link(line::MODEL, id, OF)?;
    let amount = match element {
        Some(_) => tx.dec(line::MODEL, id, "book_untaxed")?,
        None => Dec::ZERO,
    };
    note(tx, id, element, amount)
}

fn note(tx: &mut Tx, id: i64, element: Option<i64>, amount: Dec) -> Res<()> {
    let is_known = tx.link(line::MODEL, id, PASSED_FOR)? == element
        && tx.dec(line::MODEL, id, PASSED)? == amount;
    if is_known {
        return Ok(());
    }
    let vals = vals! { PASSED_FOR => element, PASSED => amount };
    tx.write(line::MODEL, &[id], vals)
}

fn orders_moved(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        match tx.text(order::MODEL, *id, "state")?.as_str() {
            "confirmed" => check(tx, *id)?,
            // What was approved for it was approved for that order, and not for the next one.
            "cancelled" => {
                for line in tx.links(order::MODEL, *id, "line_ids")? {
                    note(tx, line, None, Dec::ZERO)?;
                }
                overrun::drop_of(tx, *id, true)?;
                stand(tx, *id, None)?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn lines_moved(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let mut orders = BTreeSet::new();
    for id in ids {
        if tx.text(line::MODEL, *id, "order_id.state")? == "confirmed" {
            orders.extend(tx.link(line::MODEL, *id, "order_id")?);
        }
    }
    for order in orders {
        check(tx, order)?;
    }
    Ok(())
}

/// Looks at every element for which a confirmed order comes to more than it did.
fn check(tx: &mut Tx, order: i64) -> Res<()> {
    let mut sums: BTreeMap<i64, (Dec, Dec)> = BTreeMap::new();
    for id in tx.links(order::MODEL, order, "line_ids")? {
        if let Some(element) = tx.link(line::MODEL, id, OF)? {
            let (now, _) = sums.entry(element).or_default();
            *now = now.add(tx.dec(line::MODEL, id, "book_untaxed")?)?;
        }
        if let Some(element) = tx.link(line::MODEL, id, PASSED_FOR)? {
            let (_, was) = sums.entry(element).or_default();
            *was = was.add(tx.dec(line::MODEL, id, PASSED)?)?;
        }
        pass(tx, id)?;
    }
    for (element, (now, was)) in sums {
        if now <= was {
            continue;
        }
        let Some(own) = budget::of(tx, element)? else {
            continue;
        };
        let over = cost::figures(tx, element)?.all()?.sub(own)?;
        if over.is_positive() {
            exceed(
                tx,
                &overrun::Over {
                    order,
                    element,
                    amount: now,
                    budget: own,
                    over,
                },
                was.is_positive(),
            )?;
        }
    }
    Ok(())
}

fn exceed(tx: &mut Tx, found: &overrun::Over, is_ordered: bool) -> Res<()> {
    let rule = tx.text(order::MODEL, found.order, &format!("company_id.{RULE}"))?;
    let name = named(tx, found)?;
    match rule.as_str() {
        BLOCK => Err(Error::Invalid(format!(
            "프로젝트 작업의 예산을 넘어 발주할 수 없습니다({name}). 프로젝트 책임자에게 예산을 바꾸어 달라고 하십시오."
        ))),
        APPROVE if overrun::is_approved(tx, found)? => stand(tx, found.order, Some("approved")),
        APPROVE if is_ordered => Err(Error::Invalid(format!(
            "프로젝트 작업의 예산을 넘어 늘릴 수 없습니다({name}). 늘릴 만큼 새 발주를 만들어 예산 승인을 받으십시오."
        ))),
        APPROVE => Err(Error::Invalid(format!(
            "프로젝트 작업의 예산을 넘어 승인이 필요합니다({name}). '예산 승인 부탁'을 누르고 승인되면 다시 발주하십시오."
        ))),
        _ => {
            overrun::create(tx, found, overrun::NOTED)?;
            stand(tx, found.order, Some("over"))
        }
    }
}

/// The items of the order that are for the element. The name of the element itself may be none of the reader's business.
fn named(tx: &mut Tx, found: &overrun::Over) -> Res<String> {
    let mut names = Vec::new();
    for (id, element) in lines_of(tx, found.order)? {
        if element == found.element {
            names.push(tx.text(line::MODEL, id, "product_id.full_name")?);
        }
    }
    Ok(names.join(", "))
}

pub(crate) fn stand(tx: &mut Tx, order: i64, standing: Option<&str>) -> Res<()> {
    if tx.text(order::MODEL, order, STANDING)? == standing.unwrap_or("") {
        return Ok(());
    }
    let value = standing.map_or(Value::Null, Value::from);
    tx.set(order::MODEL, order, STANDING, value)
}

/// Asks for the approval of what an order would exceed. Whether it asked: the budget may well be enough.
fn ask(tx: &mut Tx, order: i64) -> Res<bool> {
    let mut sums: BTreeMap<i64, Dec> = BTreeMap::new();
    for (id, element) in lines_of(tx, order)? {
        let sum = sums.entry(element).or_default();
        *sum = sum.add(tx.dec(line::MODEL, id, "book_untaxed")?)?;
    }
    overrun::drop_of(tx, order, false)?;
    let mut has_asked = false;
    for (element, amount) in sums {
        let Some(own) = budget::of(tx, element)? else {
            continue;
        };
        // Nothing of the order has come yet, so all of it will be promised.
        let over = cost::figures(tx, element)?.all()?.add(amount)?.sub(own)?;
        let found = overrun::Over {
            order,
            element,
            amount,
            budget: own,
            over,
        };
        if amount.is_positive() && over.is_positive() && !overrun::is_approved(tx, &found)? {
            overrun::create(tx, &found, overrun::ASKED)?;
            has_asked = true;
        }
    }
    if has_asked {
        stand(tx, order, Some("asked"))?;
    }
    Ok(has_asked)
}

fn ask_action(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    let mut has_asked = false;
    for id in ids {
        if !tx.may_record(order::MODEL, *id, Access::Update)? {
            return Err(refuse("바꿀 수 없는 발주입니다."));
        }
        // Whoever asks wants to hear the answer. A program that asks can't follow anything.
        match tx.attempt(|tx| tx.follow_record(order::MODEL, *id, true)) {
            Ok(()) | Err(Error::Access(_)) => {}
            Err(other) => return Err(other),
        }
        has_asked |= tx.sudo(|tx| ask(tx, *id))?;
    }
    Ok(Outcome::Notice(if has_asked {
        "예산 승인을 부탁했습니다.".to_string()
    } else {
        "예산 안입니다. 그대로 발주하십시오.".to_string()
    }))
}

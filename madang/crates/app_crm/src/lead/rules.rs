//! What always holds for a chance, and what it notes about itself.

use super::{LOST, MODEL, OPEN, WON};
use crate::{refuse, stage, team};
use app_base::limit;
use mbase::{Error, Res};
use mkernel::*;
use std::collections::BTreeSet;

pub(super) fn first_stage(tx: &mut Tx) -> Res<Value> {
    Ok(Value::Ref(stage::first(tx, None)?))
}

pub(super) fn check_numbers(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let probability = tx.int(MODEL, *id, "probability")?;
        if !(0..=100).contains(&probability) {
            return Err(refuse("'성공 확률(%)'은 0부터 100까지입니다."));
        }
        match tx.text(MODEL, *id, "state")?.as_str() {
            WON if probability != 100 => {
                return Err(refuse("수주한 기회의 성공 확률은 100입니다."));
            }
            LOST if probability != 0 => {
                return Err(refuse("실주한 기회의 성공 확률은 0입니다."));
            }
            _ => {}
        }
        if tx.dec(MODEL, *id, "expected_revenue")?.is_negative() {
            return Err(refuse("'예상 매출'은 0 이상입니다."));
        }
        limit::check(tx, MODEL, *id, &[("expected_revenue", "예상 매출")])?;
    }
    Ok(())
}

pub(super) fn check_partner(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(MODEL, *id, "state")? == WON && tx.link(MODEL, *id, "partner_id")?.is_none() {
            return Err(refuse("'거래처'가 있어야 수주할 수 있습니다."));
        }
    }
    Ok(())
}

pub(super) fn check_user(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let user = tx.link(MODEL, *id, "user_id")?;
        let company = tx.link(MODEL, *id, "company_id")?;
        if let (Some(user), Some(company)) = (user, company)
            && !team::works_in(tx, user, company)?
        {
            return Err(refuse("'담당자'는 이 회사에서 일하는 사람이어야 합니다."));
        }
    }
    Ok(())
}

pub(super) fn check_next(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let has_action = !tx.text(MODEL, *id, "next_action")?.is_empty();
        let has_date = tx.date(MODEL, *id, "next_date")?.is_some();
        if has_action && !has_date {
            return Err(refuse("'할 날'이 있어야 다음 행동을 잊지 않습니다."));
        }
        if has_date && !has_action {
            return Err(refuse("'다음 행동'에 그날 할 일을 적으십시오."));
        }
    }
    Ok(())
}

/// A chance that comes to another team, or back from its end, may be in a stage that isn't there for it.
pub(super) fn fit_stage(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if tx.text(MODEL, *id, "state")? != OPEN {
            continue;
        }
        let team = tx.link(MODEL, *id, "team_id")?;
        let fitting = stage::of_team(tx, team)?;
        let current = tx.link(MODEL, *id, "stage_id")?;
        if !current.is_some_and(|stage| fitting.contains(&stage)) {
            let first = stage::first(tx, team)?;
            tx.set(MODEL, *id, "stage_id", first)?;
        }
    }
    Ok(())
}

pub(super) fn note_stage(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let today = tx.today();
    tx.write(MODEL, ids, vals! { "stage_since" => today })
}

pub(super) fn note_movement(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let today = tx.today();
    tx.write(MODEL, ids, vals! { "active_on" => today })
}

/// Somebody who writes a note has done something about the chance.
pub(super) fn note_post(tx: &mut Tx, entries: &[i64]) -> Res<()> {
    let mut leads = BTreeSet::new();
    for entry in entries {
        if tx.text("mail.log", *entry, "model")? == MODEL
            && tx.text("mail.log", *entry, "kind")? == "note"
        {
            leads.insert(tx.int("mail.log", *entry, "res_id")?);
        }
    }
    for lead in leads {
        if tx.exists(MODEL, lead)? {
            note_movement(tx, &[lead])?;
        }
    }
    Ok(())
}

/// The title of a chance for a message.
pub(super) fn title(tx: &mut Tx, id: i64) -> Res<String> {
    tx.text(MODEL, id, "name")
}

pub(super) fn one(ids: &[i64]) -> Res<i64> {
    match ids {
        [id] => Ok(*id),
        _ => Err(Error::Invalid(
            "한 번에 한 기회만 할 수 있습니다.".to_string(),
        )),
    }
}

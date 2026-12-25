//! What a chance fills in by itself.

use super::{LOST, MODEL, WON};
use crate::{stage, team};
use app_base::partner;
use mbase::{Date, Dec, Res, Round};
use mkernel::*;

pub(super) fn kind(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let is_inquiry = tx.link(MODEL, *id, "partner_id")?.is_none();
        tx.assign(
            MODEL,
            *id,
            "kind",
            if is_inquiry { "inquiry" } else { "chance" },
        )?;
    }
    Ok(())
}

/// The column of the board, where "수주" and "실주" stand beside the stages.
pub(super) fn column(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let column = match tx.text(MODEL, *id, "state")?.as_str() {
            WON => Some(stage::won(tx)?),
            LOST => Some(stage::lost(tx)?),
            _ => tx.link(MODEL, *id, "stage_id")?,
        };
        tx.assign(MODEL, *id, "column_id", column)?;
    }
    Ok(())
}

pub(super) fn probability(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let probability = match tx.text(MODEL, *id, "state")?.as_str() {
            WON => 100,
            LOST => 0,
            _ => tx.int(MODEL, *id, "stage_id.probability")?,
        };
        tx.assign(MODEL, *id, "probability", probability)?;
    }
    Ok(())
}

pub(super) fn weighted(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let revenue = tx.dec(MODEL, *id, "expected_revenue")?;
        let probability = Dec::from_int(tx.int(MODEL, *id, "probability")?)?;
        let step = tx.dec(MODEL, *id, "company_id.currency_id.rounding")?;
        let part = revenue.mul_div(probability, Dec::from_int(100)?)?;
        let part = if step.is_positive() {
            part.round_step(step, Round::HalfUp)?
        } else {
            part
        };
        tx.assign(MODEL, *id, "weighted", part)?;
    }
    Ok(())
}

/// The addresses of the partner, as far as it has any. What came from another partner goes with it, and what somebody has
/// typed stays.
pub(super) fn contact(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let partner = tx.link(MODEL, *id, "partner_id")?;
        let before = tx.link(MODEL, *id, "contact_from_id")?;
        let gone = addresses(tx, before.filter(|_| before != partner))?;
        for ((name, value), (_, gone)) in addresses(tx, partner)?.into_iter().zip(gone) {
            let is_gone = !gone.is_empty() && tx.text(MODEL, *id, name)? == gone;
            if !value.is_empty() || is_gone {
                tx.assign(MODEL, *id, name, value)?;
            }
        }
        tx.assign(MODEL, *id, "contact_from_id", partner)?;
    }
    Ok(())
}

/// Whoever tries several partners on a form saves what it shows in the end, and not what was there before the first one.
pub(super) fn keep_contact(tx: &mut Tx, id: i64) -> Res<()> {
    for name in ["email", "phone", "company_name", "contact_name"] {
        let shown = tx.get(MODEL, id, name)?;
        tx.set(MODEL, id, name, shown)?;
    }
    Ok(())
}

/// What a chance takes from its partner, with empty texts for what there isn't.
fn addresses(tx: &mut Tx, partner: Option<i64>) -> Res<[(&'static str, String); 4]> {
    let mut found = [
        ("email", String::new()),
        ("phone", String::new()),
        ("company_name", String::new()),
        ("contact_name", String::new()),
    ];
    let Some(partner) = partner else {
        return Ok(found);
    };
    let [email, phone, company, contact] = &mut found;
    email.1 = tx.text(partner::MODEL, partner, "email")?;
    phone.1 = tx.text(partner::MODEL, partner, "phone")?;
    if phone.1.is_empty() {
        phone.1 = tx.text(partner::MODEL, partner, "mobile")?;
    }
    if tx.text(partner::MODEL, partner, "commercial_id.type")? == "company" {
        company.1 = tx.text(partner::MODEL, partner, "commercial_id.name")?;
    }
    if tx.text(partner::MODEL, partner, "type")? != "company" {
        contact.1 = tx.text(partner::MODEL, partner, "name")?;
    }
    Ok(found)
}

/// Stored rather than shown, so that a partner can list its chances.
pub(super) fn commercial(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let top = tx.link(MODEL, *id, "partner_id.commercial_id")?;
        tx.assign(MODEL, *id, "commercial_id", top)?;
    }
    Ok(())
}

/// Whom it is about. An inquiry has no partner yet, only what somebody wrote down.
pub(super) fn who(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let mut found = String::new();
        for path in ["commercial_id.label", "company_name", "contact_name"] {
            if found.is_empty() {
                found = tx.text(MODEL, *id, path)?;
            }
        }
        tx.assign(MODEL, *id, "who", found)?;
    }
    Ok(())
}

/// The team of whoever looks after it. A chance that nobody looks after stays with its team.
pub(super) fn team(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let user = tx.link(MODEL, *id, "user_id")?;
        if user.is_none() && !tx.is_new(MODEL, *id)? {
            continue;
        }
        let company = tx.link(MODEL, *id, "company_id")?;
        let team = team::of(tx, user, company)?;
        tx.assign(MODEL, *id, "team_id", team)?;
    }
    Ok(())
}

pub(super) fn next(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let (mut state, mut words) = (None, String::new());
        let mut step = tx.text(MODEL, *id, "next_action")?;
        if tx.text(MODEL, *id, "state")? == super::OPEN {
            match tx.date(MODEL, *id, "next_date")? {
                Some(date) => words = format!("{step} ({})", when(date, tx.today())),
                None => {
                    state = Some("none");
                    step = "다음 행동 없음".to_string();
                }
            }
        }
        tx.assign(MODEL, *id, "next_step", step)?;
        tx.assign(MODEL, *id, "next_state", state.map(|text| text.to_string()))?;
        tx.assign(MODEL, *id, "next_text", words)?;
    }
    Ok(())
}

/// How a day looks from today: "3일 지남", "오늘", "내일", "12월 30일".
fn when(date: Date, today: Date) -> String {
    match date.days_since(today) {
        0 => "오늘".to_string(),
        1 => "내일".to_string(),
        days if days < 0 => format!("{}일 지남", days.saturating_neg()),
        _ if date.year() == today.year() => format!("{}월 {}일", date.month(), date.day()),
        _ => date.korean(),
    }
}

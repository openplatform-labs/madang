//! Puts the chances of the demo into the past. Each lives through the same functions that users press, and then gets the
//! days on which that would have been.

use super::chances::{Chance, End};
use super::inquiries::Inquiry;
use crate::{lead, lost_reason, stage, tag};
use app_base::partner;
use mbase::{Date, DateTime, Dec, Error, Res};
use mkernel::*;

const NOON: i64 = 12 * 60 * 60;

/// What chances and inquiries have in common.
struct Life<'d> {
    came: i32,
    active: i32,
    notes: &'d [(i32, &'d str)],
    next: Option<(&'d str, i32)>,
    end: End,
}

pub(super) fn chance(tx: &mut Tx, chance: &Chance) -> Res<()> {
    let mut vals = vals! {
        "name" => chance.name,
        "partner_id" => customer(tx, chance.partner, chance.contact)?,
        "expected_revenue" => Dec::from_int(chance.amount)?,
        "stage_id" => stage_named(tx, chance.stage)?,
        "is_important" => chance.is_important,
        "tag_ids" => tags(tx, chance.tags)?,
        "user_id" => person(tx, chance.who)?,
    };
    if let Some(close) = chance.close {
        vals.put("close_date", day(tx, close)?);
    }
    let life = Life {
        came: chance.came,
        active: chance.active,
        notes: chance.notes,
        next: chance.next,
        end: chance.end,
    };
    let id = live(tx, vals, &life)?;
    let since = match chance.end {
        End::Open => chance.since,
        End::Won(ago) | End::Lost(ago, _) => ago,
    };
    let since = day(tx, since.saturating_neg())?;
    tx.write(lead::MODEL, &[id], vals! { "stage_since" => since })
}

pub(super) fn inquiry(tx: &mut Tx, inquiry: &Inquiry) -> Res<()> {
    let vals = vals! {
        "name" => inquiry.name,
        "company_name" => inquiry.company,
        "contact_name" => inquiry.contact,
        "phone" => inquiry.phone,
        "email" => inquiry.email,
        "note" => inquiry.note,
        "user_id" => person(tx, inquiry.who)?,
    };
    let life = Life {
        came: inquiry.came,
        active: inquiry.active,
        notes: &[],
        next: inquiry.next,
        end: inquiry.end,
    };
    live(tx, vals, &life)?;
    Ok(())
}

fn live(tx: &mut Tx, vals: Vals, life: &Life) -> Res<i64> {
    let came = day(tx, life.came.saturating_neg())?;
    let mut vals = vals
        .set("date", came)
        .set("stage_since", came)
        .set("code", tx.next_number(lead::MODEL, came)?);
    if let Some((action, days)) = life.next {
        vals.put("next_action", action);
        vals.put("next_date", day(tx, days)?);
    }
    // The hooks note today as the day of the last movement, so they have to be through before it is put back.
    let id = tx.attempt(|tx| {
        let id = tx.create(lead::MODEL, vals)?;
        for (ago, text) in life.notes {
            note(tx, id, *ago, text)?;
        }
        match life.end {
            End::Open => {}
            End::Won(_) => lead::win(tx, &[id])?,
            End::Lost(_, reason) => {
                let reason = named(tx, lost_reason::MODEL, reason)?;
                lead::lose(tx, &[id], reason, "")?;
            }
        }
        Ok(id)
    })?;
    let mut past = vals! { "active_on" => day(tx, life.active.saturating_neg())? };
    if let End::Won(ago) | End::Lost(ago, _) = life.end {
        past.put("closed_on", day(tx, ago.saturating_neg())?);
    }
    tx.write(lead::MODEL, &[id], past)?;
    Ok(id)
}

/// A note that the person of the chance wrote around noon some days ago.
fn note(tx: &mut Tx, id: i64, ago: i32, text: &str) -> Res<()> {
    let entry = tx.post(lead::MODEL, id, text)?;
    let start = DateTime::start_of(day(tx, ago.saturating_neg())?, tx.zone())?;
    let vals = vals! {
        "date" => start.add_secs(NOON)?,
        "user_id" => tx.link(lead::MODEL, id, "user_id")?,
    };
    tx.write("mail.log", &[entry], vals)
}

fn day(tx: &Tx, days: i32) -> Res<Date> {
    tx.today().add_days(days)
}

fn person(tx: &mut Tx, login: &str) -> Res<Option<i64>> {
    if login.is_empty() {
        return Ok(None);
    }
    app_base::demo::user(tx, login).map(Some)
}

fn customer(tx: &mut Tx, code: &str, contact: &str) -> Res<i64> {
    let company = app_base::demo::partner(tx, code)?;
    if contact.is_empty() {
        return Ok(company);
    }
    let known = field("parent_id")
        .eq(company)
        .and(field("name").eq(contact));
    let found = tx.find(partner::MODEL, known)?;
    found.ok_or_else(|| Error::Bug(format!("the demo has no {contact} at {code}")))
}

fn stage_named(tx: &mut Tx, name: &str) -> Res<i64> {
    named(tx, stage::MODEL, name)
}

fn named(tx: &mut Tx, model: &str, name: &str) -> Res<i64> {
    let found = tx.find(model, field("name").eq(name))?;
    found.ok_or_else(|| Error::Bug(format!("the demo needs {model} {name}")))
}

fn tags(tx: &mut Tx, names: &[&str]) -> Res<Vec<i64>> {
    let mut ids = Vec::new();
    for name in names {
        ids.push(match tx.find(tag::MODEL, field("name").eq(*name))? {
            Some(known) => known,
            None => tx.create(tag::MODEL, vals! { "name" => *name })?,
        });
    }
    Ok(ids)
}

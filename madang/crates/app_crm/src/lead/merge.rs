//! Several chances that turn out to be one.

use super::rules::title;
use super::{MODEL, OPEN};
use crate::{refuse, stage};
use mbase::{Error, Res};
use mkernel::*;
use std::cmp::Reverse;

/// More at once is a mistake rather than a wish.
const MOST: usize = 5;

/// The first that has a value gives it to the one that stays. The next action goes as a pair.
const TAKEN: [&[&str]; 9] = [
    &["partner_id"],
    &["company_name"],
    &["contact_name"],
    &["email"],
    &["phone"],
    &["user_id"],
    &["expected_revenue"],
    &["close_date"],
    &["next_date", "next_action"],
];

pub(super) fn merge(tx: &mut Tx, _: &[i64], args: &Vals) -> Res<Outcome> {
    let stays = args
        .link("stays")
        .map_err(|_| refuse("'남길 기회'를 고르십시오."))?;
    let mut others = args.value("others").ids().to_vec();
    others.retain(|id| *id != stays);
    if others.is_empty() {
        return Err(refuse("'합칠 기회'를 하나 이상 고르십시오."));
    }
    if others.len() >= MOST {
        return Err(Error::Invalid(format!(
            "'합칠 기회'가 너무 많습니다. 한 번에 {MOST}건까지 합칩니다."
        )));
    }
    let others = by_confidence(tx, &others)?;
    check(tx, stays, &others)?;
    let mut names = Vec::new();
    for id in &others {
        names.push(format!(
            "{} {}",
            tx.text(MODEL, *id, "code")?,
            title(tx, *id)?
        ));
    }
    gather(tx, stays, &others)?;
    let names = names.join(", ");
    tx.post(MODEL, stays, &format!("합친 기회: {names}"))?;
    let vals = vals! { "merged_into_id" => stays };
    // The hooks of later modules move their documents over before the others are gone.
    tx.sudo(|tx| {
        tx.attempt(|tx| tx.write(MODEL, &others, vals))?;
        move_notes(tx, stays, &others)?;
        move_activities(tx, stays, &others)?;
        move_followers(tx, stays, &others)?;
        tx.delete(MODEL, &others)
    })?;
    Ok(Outcome::open(MODEL, stays))
}

/// The dialog has offered only what the user may see, but its answers come from the browser.
fn check(tx: &mut Tx, stays: i64, others: &[i64]) -> Res<()> {
    let company = tx.link(MODEL, stays, "company_id")?;
    for id in std::iter::once(&stays).chain(others) {
        if !tx.may_record(MODEL, *id, Access::Update)? {
            return Err(refuse("고를 수 없는 기회가 있습니다."));
        }
        if tx.text(MODEL, *id, "state")? != OPEN {
            return Err(Error::Invalid(format!(
                "'{}'은(는) 이미 끝난 기회라 합칠 수 없습니다.",
                title(tx, *id)?
            )));
        }
        if tx.link(MODEL, *id, "company_id")? != company {
            return Err(refuse("다른 회사의 기회와는 합칠 수 없습니다."));
        }
    }
    Ok(())
}

fn gather(tx: &mut Tx, stays: i64, others: &[i64]) -> Res<()> {
    let mut vals = Vals::new();
    for group in TAKEN {
        let lead = group.first().copied().unwrap_or_default();
        if !is_blank(&tx.get(MODEL, stays, lead)?) {
            continue;
        }
        for id in others {
            if !is_blank(&tx.get(MODEL, *id, lead)?) {
                for name in group {
                    vals.put(name, tx.get(MODEL, *id, name)?);
                }
                break;
            }
        }
    }
    let mut tags = tx.links(MODEL, stays, "tag_ids")?;
    let mut notes = vec![tx.text(MODEL, stays, "note")?];
    for id in others {
        for tag in tx.links(MODEL, *id, "tag_ids")? {
            if !tags.contains(&tag) {
                tags.push(tag);
            }
        }
        notes.push(tx.text(MODEL, *id, "note")?);
        if tx.flag(MODEL, *id, "is_important")? {
            vals.put("is_important", true);
        }
    }
    notes.retain(|note| !note.is_empty());
    vals.put("tag_ids", tags);
    vals.put("note", notes.join("\n\n"));
    tx.write(MODEL, &[stays], vals)
}

fn is_blank(value: &Value) -> bool {
    value.is_empty() || matches!(value, Value::Dec(amount) if amount.is_zero())
}

fn move_notes(tx: &mut Tx, stays: i64, others: &[i64]) -> Res<()> {
    let theirs = field("model")
        .eq(MODEL)
        .and(field("res_id").is_in(others))
        .and(field("kind").eq("note"));
    let entries = tx.search("mail.log", theirs)?;
    tx.write("mail.log", &entries, vals! { "res_id" => stays })
}

/// Somebody still has to do it.
fn move_activities(tx: &mut Tx, stays: i64, others: &[i64]) -> Res<()> {
    let theirs = field("model").eq(MODEL).and(field("res_id").is_in(others));
    let found = tx.search("mail.activity", theirs)?;
    tx.write("mail.activity", &found, vals! { "res_id" => stays })
}

/// Who has followed one of them hears of the one that stays, and keeps the drafts.
fn move_followers(tx: &mut Tx, stays: i64, others: &[i64]) -> Res<()> {
    for id in others {
        for name in ["mail.follower", "mail.news", "mail.outbox", "mail.draft"] {
            let of = |id: i64| field("model").eq(MODEL).and(field("res_id").eq(id));
            for found in tx.search(name, of(*id))? {
                let user = tx.link(name, found, "user_id")?;
                let same = of(stays).and(field("user_id").eq(user));
                let is_each = ["mail.news", "mail.draft"].contains(&name);
                if is_each || tx.find(name, same)?.is_none() {
                    tx.set(name, found, "res_id", stays)?;
                }
            }
        }
    }
    Ok(())
}

/// The one that has come furthest first: with a partner, in a late stage, likely, and the older one of two equals.
fn by_confidence(tx: &mut Tx, ids: &[i64]) -> Res<Vec<i64>> {
    let mut keyed = Vec::new();
    for id in ids {
        if !tx.may_record(MODEL, *id, Access::Read)? {
            return Err(refuse("고를 수 없는 기회가 있습니다."));
        }
        let has_partner = tx.link(MODEL, *id, "partner_id")?.is_some();
        let stage = tx.link(MODEL, *id, "stage_id")?;
        let place = match stage {
            Some(stage) => tx.int(stage::MODEL, stage, "sequence")?,
            None => 0,
        };
        let probability = tx.int(MODEL, *id, "probability")?;
        keyed.push((
            Reverse(has_partner),
            Reverse(place),
            Reverse(probability),
            *id,
        ));
    }
    keyed.sort();
    Ok(keyed.into_iter().map(|(.., id)| id).collect())
}

/// The chances that were selected in a list, or this one and others that look the same.
pub(super) fn chosen(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Vals> {
    let mut ids = by_confidence(tx, ids)?;
    if let [only] = ids.as_slice() {
        let only = *only;
        ids.extend(alike(tx, only)?);
    }
    let Some((stays, others)) = ids.split_first() else {
        return Ok(Vals::new());
    };
    Ok(vals! { "stays" => Value::Ref(*stays), "others" => others.to_vec() })
}

/// Open chances with the same partner or address, as far as the user may see them.
fn alike(tx: &mut Tx, id: i64) -> Res<Vec<i64>> {
    let mut same = Domain::Nothing;
    for name in ["commercial_id", "email", "phone"] {
        let value = tx.get(MODEL, id, name)?;
        if !value.is_empty() {
            same = same.or(field(name).eq(value));
        }
    }
    let company = tx.link(MODEL, id, "company_id")?;
    let open = field("state")
        .eq(OPEN)
        .and(field("company_id").eq(company))
        .and(field("id").ne(id));
    tx.page(
        MODEL,
        &Query::new(open.and(same)).page(0, MOST.saturating_sub(1)),
    )
}

//! Where a partner is, and which of its addresses a document goes to.

use super::{MODEL, follow, home_country};
use crate::{country, refuse};
use mbase::Res;
use mkernel::*;

pub(super) const ADDRESS: [&str; 6] =
    ["country_id", "zip", "state_id", "city", "street", "street2"];

pub(super) fn register(b: &mut Builder) -> Res<()> {
    let mut partner = b.extend(MODEL);
    for (name, field) in [
        ("country_id", many2one("국가", country::MODEL)),
        ("zip", text("우편번호")),
        (
            "state_id",
            many2one("시·도", country::STATES).limit_to(field("country_id").eq(this("country_id"))),
        ),
        ("city", text("시·군·구")),
        ("street", text("도로명 주소")),
        ("street2", text("상세 주소")),
    ] {
        partner = partner.field(name, field.stored().editable().recursive());
    }
    let mut deps = vec!["parent_id".to_string(), "type".to_string()];
    deps.extend(ADDRESS.iter().map(|field| format!("parent_id.{field}")));
    let deps: Vec<&str> = deps.iter().map(|dep| dep.as_str()).collect();
    let mut own = deps.clone();
    own.extend(ADDRESS);
    let mut computed = ADDRESS.to_vec();
    computed.push("address_from_id");
    partner
        .field(
            "address_from_id",
            many2one("주소를 가져온 회사", MODEL).stored(),
        )
        .compute(&computed, follow_address, &deps)
        .field(
            "address",
            text("주소").compute(
                address,
                &[
                    "zip",
                    "city",
                    "street",
                    "street2",
                    "state_id.name",
                    "country_id.name",
                    "country_id.address_order",
                ],
            ),
        )
        .constraint(&own, check_address)
        // A new form also runs the handlers of its defaults, and `active` has one.
        .onchange(&["active"], start_at_home)
        .onchange(&["country_id"], drop_foreign_state)
        .onchange(&["parent_id"], keep_address)
        .done()
}

/// A contact sits where the company sits, if that is known. Other kinds of addresses are their own.
fn sits_with_parent(tx: &mut Tx, id: i64) -> Res<bool> {
    if tx.link(MODEL, id, "parent_id")?.is_none() || tx.text(MODEL, id, "type")? != "contact" {
        return Ok(false);
    }
    for field in ADDRESS {
        if !tx.get(MODEL, id, &format!("parent_id.{field}"))?.is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A contact that moves on to another company leaves the address of the first behind.
fn follow_address(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        let parent = tx.link(MODEL, *id, "parent_id")?;
        let before = tx.link(MODEL, *id, "address_from_id")?;
        if sits_with_parent(tx, *id)? {
            follow(tx, &[*id], &ADDRESS)?;
        } else if before != parent && has_address_of(tx, *id, before)? {
            for field in ADDRESS {
                tx.assign(MODEL, *id, field, Value::Null)?;
            }
        }
        tx.assign(MODEL, *id, "address_from_id", parent)?;
    }
    Ok(())
}

fn has_address_of(tx: &mut Tx, id: i64, company: Option<i64>) -> Res<bool> {
    let Some(company) = company else {
        return Ok(false);
    };
    if tx.text(MODEL, id, "type")? != "contact" {
        return Ok(false);
    }
    for field in ADDRESS {
        if tx.get(MODEL, id, field)? != tx.get(MODEL, company, field)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whoever tries several companies on a form saves what it shows in the end, and not what was there before the first one.
fn keep_address(tx: &mut Tx, id: i64) -> Res<()> {
    if sits_with_parent(tx, id)? {
        return Ok(());
    }
    for field in ADDRESS {
        let shown = tx.get(MODEL, id, field)?;
        tx.set(MODEL, id, field, shown)?;
    }
    Ok(())
}

fn check_address(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    for id in ids {
        if !sits_with_parent(tx, *id)? {
            continue;
        }
        for field in ADDRESS {
            let above = tx.get(MODEL, *id, &format!("parent_id.{field}"))?;
            if tx.get(MODEL, *id, field)? != above {
                return Err(refuse(
                    "담당자의 주소는 소속 회사와 같습니다. 다른 주소를 적으려면 종류를 바꿔 주십시오.",
                ));
            }
        }
    }
    Ok(())
}

fn start_at_home(tx: &mut Tx, id: i64) -> Res<()> {
    let is_top = tx.link(MODEL, id, "parent_id")?.is_none();
    if is_top && tx.link(MODEL, id, "country_id")?.is_none() {
        let country = home_country(tx)?;
        tx.set(MODEL, id, "country_id", country)?;
    }
    Ok(())
}

fn drop_foreign_state(tx: &mut Tx, id: i64) -> Res<()> {
    let country = tx.link(MODEL, id, "country_id")?;
    let state = tx.link(MODEL, id, "state_id")?;
    if state.is_some() && tx.link(MODEL, id, "state_id.country_id")? != country {
        tx.set(MODEL, id, "state_id", Value::Null)?;
    }
    Ok(())
}

/// On one line, in the order of the country. Its name is only there if it isn't ours.
fn address(tx: &mut Tx, ids: &[i64]) -> Res<()> {
    let home = home_country(tx)?;
    for id in ids {
        let state = tx.text(MODEL, *id, "state_id.name")?;
        let zip = tx.text(MODEL, *id, "zip")?;
        let city = tx.text(MODEL, *id, "city")?;
        let street = tx.text(MODEL, *id, "street")?;
        let street2 = tx.text(MODEL, *id, "street2")?;
        let country = tx.link(MODEL, *id, "country_id")?;
        let is_abroad = country.is_some() && country != home;
        let mut parts = if tx.text(MODEL, *id, "country_id.address_order")? == "small_first" {
            vec![street2, street, city, joined(&[state, zip])]
        } else {
            vec![joined(&[state, city, street]), street2]
        };
        if is_abroad {
            parts.push(tx.text(MODEL, *id, "country_id.name")?);
        }
        parts.retain(|part| !part.is_empty());
        tx.assign(MODEL, *id, "address", parts.join(", "))?;
    }
    Ok(())
}

fn joined(parts: &[String]) -> String {
    let filled: Vec<&str> = parts
        .iter()
        .map(|part| part.trim())
        .filter(|part| !part.is_empty())
        .collect();
    filled.join(" ")
}

/// The record whose address a document uses: `invoice`, `delivery` or `contact`. It looks at the partner and all below
/// it, then goes up one level at a time. Without a special address it is the company, the person or the contact that it
/// comes by first. Who may use the partner gets an answer in any case.
pub fn address_for(tx: &mut Tx, partner: i64, kind: &str) -> Res<i64> {
    tx.sudo(|tx| {
        let mut usual = None;
        let mut seen = Vec::new();
        let mut top = Some(partner);
        while let Some(here) = top {
            let mut open = vec![here];
            while let Some(id) = open.pop() {
                if seen.contains(&id) {
                    continue;
                }
                seen.push(id);
                let own = tx.text(MODEL, id, "type")?;
                if own == kind {
                    return Ok(id);
                }
                let is_usual = matches!(own.as_str(), "company" | "person" | "contact");
                if is_usual && usual.is_none() {
                    usual = Some(id);
                }
                let below = tx.search(MODEL, field("parent_id").eq(id))?;
                open.extend(below.into_iter().rev());
            }
            top = tx.link(MODEL, here, "parent_id")?;
        }
        Ok(usual.unwrap_or(partner))
    })
}

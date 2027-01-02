//! The people of a customer, as the one who manages them there may see and change them. Nobody here decides about another
//! company or about themselves.

use super::{amount, bad, denied, missing, moment, said, words};
use crate::member::{
    self, ALONE, ALONE_LIMIT, ANY, MODEL, Me, NEVER, OWN_APPROVAL, ROLES, UP_TO, VIEWER,
};
use crate::{key, mark};
use app_base::partner;
use mbase::{Dec, Error, Json, Res};
use mkernel::*;

/// Of one customer.
const MOST: usize = 100;
const LONGEST: usize = 100;

fn manager(me: &Me) -> Res<()> {
    if me.manages { Ok(()) } else { Err(denied()) }
}

fn refuse(text: &str) -> Error {
    Error::Invalid(text.to_string())
}

fn theirs(tx: &mut Tx, me: &Me) -> Res<Vec<i64>> {
    let all = Query::new(member::colleagues(me)).archived().order("email");
    tx.sudo(|tx| tx.page(MODEL, &all))
}

/// Everybody, and with what each of them signs: a key that nobody there knows has to be seen by somebody.
pub(super) fn all(tx: &mut Tx, me: &Me) -> Res<Json> {
    manager(me)?;
    let ids = theirs(tx, me)?;
    let marks = mark::of_all(tx, MODEL, &ids)?;
    tx.sudo(|tx| {
        let mut found = Vec::new();
        for id in ids {
            let mut keys = Vec::new();
            for own in key::of_member(tx, id)? {
                keys.push(Json::obj(vec![
                    ("place", words(&tx.text(key::MODEL, own, "place")?)),
                    ("made", moment(tx, key::MODEL, own, "made")?),
                    ("print", words(&tx.text(key::MODEL, own, "print")?)),
                ]));
            }
            let role = tx.text(MODEL, id, "role")?;
            let label = ROLES.iter().find(|(code, _)| *code == role);
            found.push(Json::obj(vec![
                ("mark", words(marks.get(&id).map_or("", |it| it.as_str()))),
                ("name", words(&tx.text(MODEL, id, "partner_id.name")?)),
                ("email", words(&tx.text(MODEL, id, "email")?)),
                ("role", words(&role)),
                ("role_name", words(label.map_or("", |(_, label)| *label))),
                ("alone", words(&tx.text(MODEL, id, ALONE)?)),
                ("limit", amount(tx.dec(MODEL, id, ALONE_LIMIT)?)),
                (
                    "sees_prices",
                    Json::from(tx.flag(MODEL, id, "sees_prices")?),
                ),
                ("active", Json::from(tx.flag(MODEL, id, "active")?)),
                (
                    "joined",
                    Json::from(tx.datetime(MODEL, id, "joined")?.is_some()),
                ),
                ("is_me", Json::from(id == me.id)),
                ("keys", Json::Arr(keys)),
            ]));
        }
        Ok(Json::obj(vec![
            ("rows", Json::Arr(found)),
            (
                "own_approval",
                Json::from(tx.flag(partner::MODEL, me.customer, OWN_APPROVAL)?),
            ),
            (
                "currency",
                words(&tx.link_label(MODEL, me.id, "currency_id")?),
            ),
        ]))
    })
}

/// Somebody else of their company.
fn of_body(tx: &mut Tx, me: &Me, body: &Json) -> Res<i64> {
    let mark = body.str("mark").map_err(|_| bad("mark"))?;
    // Also one that isn't in use, which may be taken up again.
    let ids = theirs(tx, me)?;
    let marks = mark::of_all(tx, MODEL, &ids)?;
    let found = marks.iter().find(|(_, own)| own.as_str() == mark);
    let id = found.map(|(id, _)| *id).ok_or_else(missing)?;
    if id == me.id {
        return Err(Error::Access(
            "자기 계정은 다른 관리자나 담당자가 바꿉니다.".to_string(),
        ));
    }
    Ok(id)
}

/// What they may do, as it was sent.
fn rights(body: &Json) -> Res<Vals> {
    let role = body.str("role").map_err(|_| bad("role"))?;
    if !ROLES.iter().any(|(code, _)| *code == role) {
        return Err(bad("role"));
    }
    let sees = body
        .get("sees_prices")
        .and_then(Json::as_bool)
        .ok_or_else(|| bad("sees_prices"))?;
    if role != VIEWER && !sees {
        return Err(refuse("단가를 보지 않는 사람은 '조회'만 할 수 있습니다."));
    }
    let alone = body.str("alone").map_err(|_| bad("alone"))?;
    if ![ANY, UP_TO, NEVER].contains(&alone) {
        return Err(bad("alone"));
    }
    let limit = match alone {
        UP_TO => body
            .dec("limit")
            .ok()
            .filter(|it| it.is_positive())
            .ok_or_else(|| refuse("혼자 주문할 금액을 0보다 크게 적으십시오."))?,
        _ => Dec::ZERO,
    };
    Ok(vals! { "role" => role, "sees_prices" => sees, ALONE => alone, ALONE_LIMIT => limit })
}

/// `{"role", "sees_prices", "alone", "limit"}` and `"mark"` with `"active"`, or `"name"` with `"email"` for somebody new.
pub(super) fn save(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    manager(me)?;
    let rights = rights(body)?;
    if body.get("mark").is_some_and(|it| *it != Json::Null) {
        let id = of_body(tx, me, body)?;
        let active = body
            .get("active")
            .and_then(Json::as_bool)
            .ok_or_else(|| bad("active"))?;
        tx.sudo(|tx| tx.write(MODEL, &[id], rights.set("active", active)))?;
        return all(tx, me);
    }
    let name = said(body, "name")?;
    let email = member::spelling(&said(body, "email")?);
    if name.is_empty() || name.chars().count() > LONGEST || name.contains('\n') {
        return Err(refuse("이름을 적으십시오."));
    }
    if theirs(tx, me)?.len() >= MOST {
        return Err(Error::Conflict(format!(
            "한 회사에 계정은 {MOST}개까지입니다. 담당자에게 문의하십시오."
        )));
    }
    tx.sudo(|tx| {
        let known = Query::new(field("email").eq(&email)).archived();
        if !tx.page(MODEL, &known)?.is_empty() {
            return Err(refuse(
                "이 이메일로는 계정을 만들 수 없습니다. 담당자에게 문의하십시오.",
            ));
        }
        let person = vals! {
            "name" => name, "type" => "contact", "parent_id" => me.customer, "email" => &email,
        };
        let person = tx.create(partner::MODEL, person)?;
        let vals = rights
            .set("partner_id", person)
            .set("email", &email)
            .set("company_id", me.company)
            .set("channel_ids", vec![me.channel]);
        tx.create(MODEL, vals)
    })?;
    all(tx, me)
}

/// `{"mark"}`. The code is told once, and ends the password that they had.
pub(super) fn invite(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    manager(me)?;
    let id = of_body(tx, me, body)?;
    tx.sudo(|tx| {
        if !tx.flag(MODEL, id, "active")? {
            return Err(Error::Conflict(
                "쓰지 않는 계정입니다. 먼저 다시 쓰게 하십시오.".to_string(),
            ));
        }
        let code = member::make_code(tx, id)?;
        tx.post(MODEL, id, "고객사의 관리자가 초대했습니다.")?;
        Ok(Json::obj(vec![
            ("name", words(&tx.text(MODEL, id, "partner_id.name")?)),
            ("code", words(&code)),
        ]))
    })
}

/// `{"own_approval"}`
pub(super) fn rule(tx: &mut Tx, me: &Me, body: &Json) -> Res<Json> {
    manager(me)?;
    let own = body
        .get("own_approval")
        .and_then(Json::as_bool)
        .ok_or_else(|| bad("own_approval"))?;
    tx.sudo(|tx| tx.set(partner::MODEL, me.customer, OWN_APPROVAL, own))?;
    all(tx, me)
}

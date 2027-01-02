//! The one who manages the people of a customer, and how far that goes.

use crate::approvals::team;
use crate::setup::*;
use app_base::partner;
use app_commerce::{channel, mark, member};
use mbase::{Json, Res};
use mkernel::*;

const NEW: &str = r#"{"name":"갑 새사람","email":"New@Example.com","role":"buyer","sees_prices":true,"alone":"limit","limit":"50000"}"#;

fn row<'a>(told: &'a Json, name: &str) -> &'a Json {
    let rows = told.arr("rows").unwrap();
    rows.iter()
        .find(|it| it.str("name").unwrap() == name)
        .unwrap()
}

#[test]
fn they_invite_somebody_who_then_comes_in() -> Res<()> {
    let mut team = team()?;
    let admin = team.admin.clone();
    let told = team.shop.ask(&admin, "people/save", NEW)?;
    let new = row(&told, "갑 새사람");
    assert_eq!(new.str("email")?, "new@example.com");
    assert_eq!(new.get("joined"), Some(&Json::from(false)));
    let one = format!(r#"{{"mark":"{}"}}"#, new.str("mark")?);
    let told = team.shop.ask(&admin, "people/invite", &one)?;
    let code = told.str("code")?.to_string();
    let (channel, customer) = (team.shop.channel, admin.customer);
    team.shop.work(|tx| {
        let id = member::invited(tx, channel, &code)?.unwrap();
        assert_eq!(
            tx.link(member::MODEL, id, "partner_id.commercial_id")?,
            Some(customer)
        );
        assert_eq!(tx.links(member::MODEL, id, "channel_ids")?, vec![channel]);
        assert_eq!(
            tx.dec(member::MODEL, id, member::ALONE_LIMIT)?,
            dec("50000")
        );
        member::set_password(tx, id, "hash")?;
        assert!(member::entrance(tx, id, channel)?.is_some());
        Ok(())
    })?;
    // Once more with the same address, also in other letters.
    assert!(said(&team.shop.ask(&admin, "people/save", NEW)).starts_with("422"));
    team.shop.end()
}

#[test]
fn they_decide_about_their_own_company_and_not_about_themselves() -> Res<()> {
    let mut team = team()?;
    let (admin, eul) = (team.admin.clone(), team.shop.eul.clone());
    let marks = team.shop.work(|tx| {
        Ok((
            mark::of(tx, member::MODEL, admin.member)?,
            mark::of(tx, member::MODEL, eul.member)?,
        ))
    })?;
    let rights = r#""role":"admin","sees_prices":true,"alone":"any","active":true"#;
    for (mark, state) in [
        (&marks.0, "403"),
        (&marks.1, "404"),
        (&String::new(), "404"),
    ] {
        for path in ["people/save", "people/invite"] {
            let body = format!(r#"{{"mark":"{mark}",{rights}}}"#);
            let told = said(&team.shop.ask(&admin, path, &body));
            assert!(told.starts_with(state), "{path}: {told}");
        }
    }
    let told = team.shop.ask(&admin, "people", "{}")?;
    assert_eq!(told.arr("rows")?.len(), 5);
    assert!(!told.to_string().contains("을회사"), "{told}");
    // Nobody else manages, not even who approves.
    for side in [
        team.buyer.clone(),
        team.approver.clone(),
        team.viewer.clone(),
    ] {
        for (path, body) in [
            ("people", "{}".to_string()),
            ("people/save", NEW.to_string()),
            ("people/invite", format!(r#"{{"mark":"{}"}}"#, marks.0)),
            ("people/rule", r#"{"own_approval":true}"#.to_string()),
        ] {
            let told = said(&team.shop.ask(&side, path, &body));
            assert!(told.starts_with("403"), "{path}: {told}");
        }
    }
    team.shop.end()
}

#[test]
fn what_they_take_away_is_gone_at_once() -> Res<()> {
    let mut team = team()?;
    let (admin, buyer, channel) = (team.admin.clone(), team.buyer.clone(), team.shop.channel);
    let mark = team
        .shop
        .work(|tx| mark::of(tx, member::MODEL, buyer.member))?;
    let change = |role: &str, active: bool| {
        format!(
            r#"{{"mark":"{mark}","role":"{role}","sees_prices":false,"alone":"any","active":{active}}}"#
        )
    };
    // Who doesn't see prices can't order.
    assert!(said(&team.shop.ask(&admin, "people/save", &change("buyer", true))).starts_with("422"));
    team.shop
        .ask(&admin, "people/save", &change("viewer", true))?;
    let goods = team.shop.mark.clone();
    assert!(said(&team.shop.cart(&buyer, &goods, 1).map(|_| Json::Null)).starts_with("403"));
    team.shop
        .ask(&admin, "people/save", &change("viewer", false))?;
    team.shop.work(|tx| {
        assert!(member::entrance(tx, buyer.member, channel)?.is_none());
        Ok(())
    })?;
    // They see those that they have closed, and may open them again.
    let told = team.shop.ask(&admin, "people", "{}")?;
    assert_eq!(
        row(&told, "갑회사 구매자").get("active"),
        Some(&Json::from(false))
    );
    team.shop
        .ask(&admin, "people/save", &change("viewer", true))?;
    team.shop.end()
}

#[test]
fn another_channel_has_its_own_people() -> Res<()> {
    let mut team = team()?;
    let (admin, buyer) = (team.admin.clone(), team.buyer.clone());
    let mark = team.shop.work(|tx| {
        let other = tx.create(channel::MODEL, vals! { "name" => "다른 매장" })?;
        tx.set(member::MODEL, buyer.member, "channel_ids", vec![other])?;
        mark::of(tx, member::MODEL, buyer.member)
    })?;
    let told = said(
        &team
            .shop
            .ask(&admin, "people/invite", &format!(r#"{{"mark":"{mark}"}}"#)),
    );
    assert!(told.starts_with("404"), "{told}");
    let customer = admin.customer;
    team.shop
        .work(|tx| tx.set(partner::MODEL, customer, "active", true))?;
    team.shop.end()
}

//! The administrator sets up the company, the people and their rights.

use crate::setup::{find, shop};
use app_base::{MODULE, PARTNER_MANAGER, SYSTEM, USER};
use mbase::{Json, Res};
use mkernel::*;
use mui::testing::{Browser, open, user};

fn words(browser: &Browser, path: &str) -> String {
    let found = browser.data("main", path);
    found.as_str().unwrap_or("").to_string()
}

fn figures(browser: &Browser) -> Vec<String> {
    let Some(part) = browser.component("main", "stats") else {
        return Vec::new();
    };
    let ids = part.arr("children").unwrap().iter();
    ids.map(|id| {
        let tile = browser.component("main", id.as_str().unwrap()).unwrap();
        tile.str("label").unwrap().to_string()
    })
    .collect()
}

#[test]
fn a_new_company_is_led_through_what_it_still_lacks() -> Res<()> {
    let app = open(&[MODULE])?;
    let admin = app.run(&Ctx::system(), |tx| tx.xid("base.admin"))?;
    let door = app.admin();
    let mut administration = Browser::of(&door, admin)?;
    administration.visit("home")?;
    assert_eq!(figures(&administration), ["우리 회사", "사용자"]);
    let mut browser = Browser::of(&app, admin)?;
    browser.visit("home")?;
    assert_eq!(figures(&browser), ["거래처", "상품"]);
    app.run(&Ctx::system(), |tx| {
        let company = tx.xid("base.company")?;
        tx.set("res.company", company, "business_number", "000-81-00014")?;
        tx.create("res.partner", vals! { "name" => "첫 고객" })
    })?;
    user(&app, "second", &[USER])?;
    browser.visit("home")?;
    assert_eq!(figures(&browser), ["상품"]);
    administration.visit("home")?;
    assert!(figures(&administration).is_empty());
    Ok(())
}

#[test]
fn a_user_without_a_password_is_pointed_out_with_the_way_to_one() -> Res<()> {
    let app = shop()?;
    let boss = user(&app, "boss", &[SYSTEM])?;
    let clerk = user(&app, "clerk", &[USER])?;
    let fresh = app.run(&Ctx::system(), |tx| {
        tx.create(
            "res.users",
            vals! { "name" => "새 사람", "login" => "fresh" },
        )
    })?;
    let admin = app.admin();
    let mut browser = Browser::of(&admin, boss)?;
    let is_warned = |browser: &mut Browser, id: i64| -> Res<bool> {
        browser.visit(&format!("form/res.users/{id}"))?;
        let warning = browser.component("main", "warning");
        Ok(warning.is_some_and(|warning| warning.to_string().contains("비밀번호가 없어")))
    };
    let ways = |browser: &Browser| {
        let words = r#""label":"비밀번호 새로 정하기""#;
        let page = Json::Arr(browser.components("main").to_vec()).to_string();
        page.matches(words).count()
    };
    assert!(is_warned(&mut browser, fresh)?);
    assert_eq!(ways(&browser), 1);
    assert!(!is_warned(&mut browser, clerk)?);
    assert_eq!(ways(&browser), 1);
    Ok(())
}

#[test]
fn a_group_says_what_it_is_for_who_is_in_it_and_what_it_allows() -> Res<()> {
    let app = shop()?;
    let boss = user(&app, "boss", &[SYSTEM])?;
    user(&app, "minjun", &[PARTNER_MANAGER])?;
    let admin = app.admin();
    let mut browser = Browser::of(&admin, boss)?;
    let group = |code: &str| find(&app, "res.groups", field("code").eq(code));
    browser.visit(&format!("form/res.groups/{}", group(PARTNER_MANAGER)?))?;
    let page = browser.data("main", "").to_string();
    for word in ["거래처, 담당자, 태그를", "minjun", "보기, 만들기"] {
        assert!(page.contains(word), "{word}: {page}");
    }
    // Who is in the group of the partners is staff as well.
    browser.visit(&format!("form/res.groups/{}", group(USER)?))?;
    assert!(browser.data("main", "").to_string().contains("minjun"));
    Ok(())
}

#[test]
fn a_note_that_the_administrator_has_written_stays() -> Res<()> {
    let app = shop()?;
    app.run(&Ctx::system(), |tx| {
        let group = tx.xid("group/base.user")?;
        tx.set("res.groups", group, "note", "우리 직원")?;
        app_base::user::explain_groups(tx, &[(USER, "다른 말")])?;
        assert_eq!(tx.text("res.groups", group, "note")?, "우리 직원");
        Ok(())
    })
}

#[test]
fn a_rule_that_limits_does_not_read_like_a_permission() -> Res<()> {
    let app = shop()?;
    let boss = user(&app, "boss", &[SYSTEM])?;
    let admin = app.admin();
    let mut browser = Browser::of(&admin, boss)?;
    let all = |browser: &Browser, field: &str| -> Vec<String> {
        let rows = browser.data("main", "/rows");
        let count = rows.as_arr().unwrap_or(&[]).len();
        (0..count)
            .map(|row| words(browser, &format!("/rows/{row}/cells/{field}")))
            .collect()
    };
    browser.visit("list/ir.access?facets=limit")?;
    let limits = all(&browser, "acts");
    assert!(!limits.is_empty());
    assert!(
        limits
            .iter()
            .all(|limit| limit.starts_with("조건에 맞는 것만 ")),
        "{limits:?}"
    );
    browser.visit("list/ir.access?facets=given")?;
    let given = all(&browser, "acts");
    assert!(given.contains(&"보기, 만들기, 고치기, 삭제".to_string()));
    assert!(!given.iter().any(|it| it.contains("조건")), "{given:?}");
    // One finds them by what they are about, not only by their key.
    browser.visit("list/ir.access?q=%EA%B1%B0%EB%9E%98%EC%B2%98")?;
    assert!(all(&browser, "what").contains(&"거래처".to_string()));
    Ok(())
}

#[test]
fn a_number_rule_shows_the_number_that_comes_next() -> Res<()> {
    let app = shop()?;
    let boss = user(&app, "boss", &[SYSTEM])?;
    let admin = app.admin();
    let mut browser = Browser::of(&admin, boss)?;
    let rule = find(&app, "ir.sequence", field("code").eq("base.partner"))?;
    let (number, id) = app.run(&Ctx::system(), |tx| {
        let number = tx.text("ir.sequence", rule, "sample")?;
        let id = tx.create("res.partner", vals! { "name" => "다음 거래처" })?;
        Ok((number, id))
    })?;
    let code = app.run(&Ctx::system(), |tx| tx.text("res.partner", id, "code"))?;
    assert_eq!(number, code);
    // A pattern that makes no sense yet doesn't get in the way of typing.
    browser.visit(&format!("form/ir.sequence/{rule}"))?;
    browser.press("main", "edit", "action", &[])?;
    browser.put("main", "/draft/prefix", Json::from("C{ye"));
    browser.press("main", "prefix", "onChange", &[])?;
    assert_eq!(browser.status, 200);
    assert_eq!(browser.notice(), "");
    Ok(())
}

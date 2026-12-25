//! What each kind of error looks like in the browser, and what is kept of the work.

use crate::office::{find, office, stored};
use mbase::{Json, Res};
use mkernel::*;
use mui::testing::Browser;

const OUT: &str = env!("CARGO_TARGET_TMPDIR");

fn done(id: i64) -> Json {
    Json::obj(vec![
        ("here", Json::from("home")),
        ("queue", Json::from("tasks")),
        ("id", Json::from(id.to_string())),
        ("action", Json::from("done")),
    ])
}

#[test]
fn each_kind_of_error_has_its_words_and_keeps_nothing() -> Res<()> {
    let office = office()?;
    let app = &office.app;
    let id = find(app, "office.task", "전화")?;
    let mut browser = Browser::of(app, office.boss)?;
    for (kind, wanted) in [
        ("invalid", "그럴 수 없습니다."),
        ("access", "그럴 수 없습니다."),
        ("not found", "그럴 수 없습니다."),
        ("conflict", "그럴 수 없습니다."),
        (
            "overflow",
            "금액이나 수량이 너무 큽니다. 적은 수를 확인해 주십시오.",
        ),
        (
            "bug",
            "내부 오류로 처리하지 못했습니다. 관리자에게 문의하십시오.",
        ),
    ] {
        app.run(&Ctx::system(), |tx| {
            tx.write("office.task", &[id], vals! { "trouble" => kind })
        })?;
        let messages = browser.act("record.action", done(id))?;
        assert_eq!(browser.status, 200, "{kind}");
        assert_eq!(browser.notice(), wanted, "{kind}");
        assert_eq!(browser.data("shell", "/notice/tone").as_str(), Some("bad"));
        assert_eq!(stored(app, "office.task", id, "name")?, "전화", "{kind}");
        // Nothing of the inside of the program reaches the browser.
        assert!(!format!("{messages:?}").contains("office.rs"), "{kind}");
    }
    browser.save(OUT, "errors")
}

#[test]
fn a_broken_storage_is_a_failure_and_the_request_may_come_again() -> Res<()> {
    let office = office()?;
    let app = &office.app;
    let id = find(app, "office.task", "전화")?;
    app.run(&Ctx::system(), |tx| {
        tx.write("office.task", &[id], vals! { "trouble" => "storage" })
    })?;
    let mut browser = Browser::of(app, office.boss)?;
    let action = Json::obj(vec![
        ("name", Json::from("record.action")),
        ("context", done(id)),
    ]);
    let message = Json::obj(vec![("action", action)]);
    assert!(browser.post_as("once", vec![message.clone()])?.is_empty());
    assert_eq!(browser.status, 500);
    app.run(&Ctx::system(), |tx| {
        tx.write("office.task", &[id], vals! { "trouble" => "" })
    })?;
    browser.post_as("once", vec![message.clone()])?;
    assert_eq!(browser.status, 200);
    assert_eq!(stored(app, "office.task", id, "name")?, "고침");

    // The first part has been done, so the whole request must not be sent again.
    let again = vals! { "trouble" => "", "name" => "전화" };
    app.run(&Ctx::system(), |tx| {
        let broken = vals! { "name" => "둘째", "trouble" => "storage" };
        tx.create("office.task", broken)?;
        tx.write("office.task", &[id], again)
    })?;
    let second = find(app, "office.task", "둘째")?;
    let action = Json::obj(vec![
        ("name", Json::from("record.action")),
        ("context", done(second)),
    ]);
    let both = vec![message, Json::obj(vec![("action", action)])];
    browser.post_as("both", both)?;
    assert_eq!(browser.status, 200);
    assert!(browser.notice().starts_with("저장소에 문제가"));
    assert_eq!(stored(app, "office.task", id, "name")?, "고침");
    Ok(())
}

#[test]
fn a_screen_that_cannot_be_shown_is_replaced_by_words() -> Res<()> {
    let office = office()?;
    let mut browser = Browser::of(&office.app, office.clerk)?;
    let secret = find(&office.app, "office.customer", "그림자")?;
    let mut screens = Vec::new();
    for place in [
        format!("form/office.book/{}", 1),
        "form/office.nothing/1".to_string(),
        "report/office.sales".to_string(),
        "report/nowhere".to_string(),
        "list/office.book".to_string(),
        "somewhere".to_string(),
    ] {
        browser.visit(&place)?;
        screens.push((
            browser.component("main", "header").cloned(),
            browser.data("main", "/notice"),
        ));
        assert!(browser.has("shell"));
    }
    // Hidden and missing look the same.
    assert!(
        screens.windows(2).all(|pair| pair[0] == pair[1]),
        "{screens:#?}"
    );
    browser.press("main", "home", "action", &[])?;
    assert_eq!(browser.location(), "home");
    assert!(browser.component("main", "queues").is_some());
    // For a hidden record it is the job of the form to say the same.
    office.app.run(&Ctx::user(office.clerk), |tx| {
        let hidden = mui::screen::must_see(tx, "office.customer", secret);
        let missing = mui::screen::must_see(tx, "office.customer", 999);
        assert!(hidden.is_err() && hidden == missing);
        Ok(())
    })?;
    browser.save(OUT, "hidden")
}

#[test]
fn an_action_out_of_place_does_nothing() -> Res<()> {
    let office = office()?;
    let mut browser = Browser::of(&office.app, office.clerk)?;
    for name in [
        "list.query",
        "list.open",
        "form.save",
        "form.edit",
        "form.discard",
        "form.change",
        "log.post",
        "record.action",
    ] {
        browser.act(name, Json::obj(vec![("here", Json::from("home"))]))?;
        assert_eq!(browser.status, 200, "{name}");
        assert_eq!(browser.notice(), "이 화면에서는 할 수 없습니다.", "{name}");
    }
    // An action that nobody has declared doesn't come from our screens.
    browser.act("form.eat", Json::obj(Vec::new()))?;
    assert_eq!(browser.status, 400);
    Ok(())
}

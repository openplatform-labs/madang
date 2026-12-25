//! Sessions, repeated requests, and errors, all through `App::respond`.

use crate::shop::with_orders;
use mbase::{Json, Res};
use mhttp::{Method, Request};
use mkernel::*;
use mui::password;
use mui::testing::Browser;

const OUT: &str = env!("CARGO_TARGET_TMPDIR");

#[test]
fn a_user_logs_in_and_out() -> Res<()> {
    let (app, _) = with_orders()?;
    let mut browser = Browser::new(&app);
    browser.start()?;
    assert!(browser.has("main") && !browser.has("shell"));

    let enter = |browser: &mut Browser, password: &str| {
        browser.press(
            "main",
            "root",
            "onLogin",
            &[("login", "clerk"), ("password", password)],
        )
    };
    enter(&mut browser, "wrong")?;
    assert!(!browser.has("shell"));
    assert_eq!(
        browser.data("main", "/notice").as_str(),
        Some("계정이나 비밀번호가 맞지 않습니다.")
    );
    enter(&mut browser, "clerkclerk")?;
    assert_eq!(browser.data("shell", "/user").as_str(), Some("clerk"));
    assert_eq!(browser.location(), "home");

    browser.press("shell", "root", "onLogout", &[])?;
    assert!(browser.has("main") && !browser.has("shell"));
    browser.start()?;
    assert!(!browser.has("shell"));
    browser.save(OUT, "login")
}

#[test]
fn an_archived_user_and_an_unknown_one_get_the_same_answer() -> Res<()> {
    let (app, clerk) = with_orders()?;
    app.run(&Ctx::system(), |tx| {
        tx.write("res.users", &[clerk], vals! { "active" => false })
    })?;
    let mut answers = Vec::new();
    for login in ["clerk", "nobody", "system"] {
        let mut browser = Browser::new(&app);
        browser.start()?;
        let typed = [("login", login), ("password", "clerkclerk")];
        browser.press("main", "root", "onLogin", &typed)?;
        assert!(!browser.has("shell"));
        answers.push(browser.data("main", "/notice"));
    }
    assert!(answers.windows(2).all(|pair| pair[0] == pair[1]));
    Ok(())
}

#[test]
fn a_session_that_ends_leaves_the_screen_alone() -> Res<()> {
    let (app, clerk) = with_orders()?;
    let mut browser = Browser::of(&app, clerk)?;
    let before = browser.data("shell", "/location");
    browser.lose_session();
    browser.visit("list/shop.order")?;
    assert_eq!(browser.status, 401);
    assert!(browser.has("main") && browser.has("shell") && browser.has("dialog"));

    // Without a login, the dialog can be closed and comes back.
    browser.press("dialog", "root", "onClose", &[])?;
    assert_eq!(browser.status, 200);
    assert!(!browser.has("dialog"));
    let args = Json::obj(vec![("query", Json::from("")), ("limit", Json::from(5i64))]);
    assert!(browser.call("commandSearch", args).is_err());
    assert_eq!(browser.status, 401);

    let typed = [("login", "clerk"), ("password", "clerkclerk")];
    let messages = browser.press("dialog", "card", "onLogin", &typed)?;
    assert!(!browser.has("dialog"));
    // The host goes to its address again when it gets a new shell, and the user would lose what was typed.
    assert!(messages.iter().all(|it| it.get("createSurface").is_none()));
    assert_eq!(browser.data("shell", "/location"), before);
    browser.save(OUT, "login_again")
}

#[test]
fn a_place_that_is_not_there_says_so() -> Res<()> {
    let (app, clerk) = with_orders()?;
    let mut browser = Browser::of(&app, clerk)?;
    browser.visit("warehouse/of/secrets")?;
    let title = browser.component("main", "header").unwrap().str("title")?;
    assert_eq!(title, "찾을 수 없습니다");
    let too_much = Json::obj(vec![("here", Json::from("home"))]);
    browser.act("form.save", too_much)?;
    assert_eq!(browser.notice(), "이 화면에서는 할 수 없습니다.");
    browser.save(OUT, "missing")
}

#[test]
fn a_request_that_makes_no_sense_is_refused() -> Res<()> {
    let (app, _) = with_orders()?;
    for body in [
        "",
        "[]",
        "{}",
        r#"{"messages":[]}"#,
        r#"{"messages":[{}],"metadata":{"rid":"a"}}"#,
        r#"{"messages":[{"action":{"name":"form.eat"}}],"metadata":{"rid":"a"}}"#,
        r#"{"messages":[{"action":{"name":"board.move","context":{"here":"home","id":"-1"}}}],"metadata":{"rid":"a"}}"#,
    ] {
        let response = app.respond(&Request::new(Method::Post, "/a2ui", body));
        assert_eq!(response.status(), 400, "{body}");
    }
    Ok(())
}

#[test]
fn only_a_few_passwords_are_checked_at_once() -> Res<()> {
    let gate = password::Gate::new(2);
    let first = gate.enter()?;
    let _second = gate.enter()?;
    assert!(gate.enter().is_err());
    drop(first);
    assert!(gate.enter().is_ok());
    Ok(())
}

#[test]
fn a_hash_fits_its_password_only() -> Res<()> {
    let hash = password::hash("비밀번호입니다", 2)?;
    assert!(password::matches("비밀번호입니다", Some(&hash), 2)?);
    assert!(!password::matches("비밀번호입니다 ", Some(&hash), 2)?);
    // Two people with the same password don't share a hash.
    assert_ne!(hash, password::hash("비밀번호입니다", 2)?);
    for broken in ["", "plain", "pbkdf2-sha256$2$$", "md5$2$00$00"] {
        assert!(!password::matches("", Some(broken), 2)?, "{broken}");
    }
    // Too long is no other mistake than too short, so both limits are said.
    for wrong in ["짧다".to_string(), "길".repeat(257)] {
        let error = password::check_new(&wrong).err().unwrap().user_message();
        assert_eq!(error, "비밀번호는 8자 이상 256자 이하여야 합니다.");
    }
    assert!(password::check_new(&"길".repeat(256)).is_ok());
    Ok(())
}

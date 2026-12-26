//! The administrator gets another password, on the real form.

use mbase::{Json, Res};
use mkernel::Ctx;
use mprogram::{first_start, standard};
use mui::App;
use mui::testing::{Browser, open, user};
use std::path::Path;

const FIRST: &str = "the-first-password";
const SECOND: &str = "the-second-password";

fn log_in<'a>(app: &'a App, password: &str) -> Res<Browser<'a>> {
    let mut browser = Browser::new(app);
    browser.start()?;
    let typed = [("login", "admin"), ("password", password)];
    browser.press("main", "root", "onLogin", &typed)?;
    Ok(browser)
}

fn ask_for(browser: &mut Browser, present: &str, new: &str) -> Res<Vec<Json>> {
    browser.put("dialog", "/answers/current", Json::from(present));
    browser.put("dialog", "/answers/password", Json::from(new));
    browser.press("dialog", "run_change_password", "action", &[])
}

fn trouble(browser: &Browser) -> String {
    let notice = browser.data("dialog", "/notice");
    let errors = browser.data("dialog", "/errors");
    format!("{notice}{errors}")
}

#[test]
fn a_changed_password_keeps_this_session_and_ends_the_others() -> Res<()> {
    let app = open(standard::MODULES)?;
    first_start::prepare(&app, Path::new("/nowhere"), Some(FIRST), None)?;
    let admin = app.run(&Ctx::system(), |tx| tx.xid("base.admin"))?;
    let mut browser = log_in(&app, FIRST)?;
    let mut other = log_in(&app, FIRST)?;
    browser.visit(&format!("form/res.users/{admin}"))?;
    browser.press("main", "run_change_password", "action", &[])?;

    ask_for(&mut browser, "a guess", SECOND)?;
    assert!(browser.has("dialog") && trouble(&browser).contains("지금 비밀번호"));
    ask_for(&mut browser, FIRST, "short")?;
    assert!(browser.has("dialog") && trouble(&browser).contains("비밀번호"));
    other.visit("home")?;
    assert_eq!(other.status, 200);

    let answer = ask_for(&mut browser, FIRST, SECOND)?;
    assert!(!browser.has("dialog"));
    assert_eq!(browser.notice(), "비밀번호를 바꾸었습니다.");
    let answer = format!("{answer:?}");
    assert!(!answer.contains(SECOND) && !answer.contains("pbkdf2"));
    browser.visit("home")?;
    assert_eq!(browser.status, 200);
    other.visit("home")?;
    assert_eq!(other.status, 401);

    assert!(!log_in(&app, FIRST)?.has("shell"));
    assert!(log_in(&app, SECOND)?.has("shell"));
    // The next start doesn't bring the first one back.
    first_start::prepare(&app, Path::new("/nowhere"), Some(FIRST), None)?;
    assert!(log_in(&app, SECOND)?.has("shell"));
    Ok(())
}

/// Two dialogs in one request, which no page of ours sends. The first asks for a new password only, and what it was
/// given must not count for the second, which also asks for the present one.
#[test]
fn one_dialog_does_not_answer_for_another() -> Res<()> {
    let app = open(standard::MODULES)?;
    first_start::prepare(&app, Path::new("/nowhere"), Some(FIRST), None)?;
    let other = user(&app, "other", &["base.user"])?;
    let admin = app.run(&Ctx::system(), |tx| tx.xid("base.admin"))?;
    let door = app.admin();
    let mut browser = log_in(&door, FIRST)?;
    let mut submits = Vec::new();
    for (id, button) in [(other, "reset_password"), (admin, "change_password")] {
        browser.visit(&format!("form/res.users/{id}"))?;
        browser.press("main", &format!("run_{button}"), "action", &[])?;
        let button = browser
            .component("dialog", &format!("run_{button}"))
            .unwrap();
        let event = button.path("/action/event").unwrap().clone();
        submits.push(Json::obj(vec![("action", event)]));
    }
    browser.put("dialog", "/answers/password", Json::from(SECOND));
    browser.post_as("both", submits)?;
    assert!(log_in(&app, FIRST)?.has("shell"));
    assert!(!log_in(&app, SECOND)?.has("shell"));
    assert_eq!(browser.status, 400);
    Ok(())
}

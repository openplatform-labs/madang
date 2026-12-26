//! Letters that belong to one person each: what a question and a loss of rights do to the screen.

use crate::office::stored;
use mbase::{Json, Res};
use mkernel::*;
use mui::testing::{Browser, open, user};
use mui::*;

const LETTERS: Module = Module {
    models,
    screens,
    admin: mui::no_screens,
};
const MODEL: &str = "letters.letter";

fn models(b: &mut Builder) -> Res<()> {
    b.model(MODEL, "편지")
        .field("name", text("제목").required())
        .field("owner_id", many2one("받은 사람", "res.users"))
        .field("answer", text("답장"))
        .action(Action::new("answer", "답장", answer))
        .action(Action::new("hand_over", "넘기기", hand_over).sudo())
        .permit("base.user", "cru", field("owner_id").eq(me()))
        .done()
}

fn answer(tx: &mut Tx, ids: &[i64], args: &Vals) -> Res<Outcome> {
    let text = args.text("answer");
    if text == "싫다" {
        return Err(mbase::Error::Invalid("더 부드럽게 적으십시오.".to_string()));
    }
    tx.write(MODEL, ids, vals! { "answer" => text })?;
    Ok(Outcome::Notice("답장했습니다.".to_string()))
}

fn hand_over(tx: &mut Tx, ids: &[i64], _: &Vals) -> Res<Outcome> {
    tx.write(MODEL, ids, vals! { "owner_id" => Value::Null })?;
    Ok(Outcome::Notice("넘겼습니다.".to_string()))
}

fn screens(s: &mut Screens) {
    s.stage("mail", "우편", StageIcon::Lead);
    s.list(
        ListView::new(MODEL, "편지")
            .stage("mail")
            .columns(&["name"]),
    );
    s.form(
        FormView::new(MODEL)
            .next("hand_over")
            .section(Section::new("main", "내용").fields(&["name", "answer"])),
    );
    s.button(MODEL, "answer", Button::new().asks("letters.answer"));
    s.dialog(
        DialogView::new("letters.answer", "답장", MODEL)
            .param(Param::text("answer", "내용").required())
            .run("answer", "보내기"),
    );
    s.queue(
        Queue::new("letters", "답할 편지", MODEL)
            .facets(&[])
            .action("answer"),
    );
}

struct Post {
    app: App,
    kim: i64,
    letter: i64,
}

fn post() -> Res<Post> {
    let app = open(&[LETTERS])?;
    let kim = user(&app, "kim", &["base.user"])?;
    let letter = app.run(&Ctx::system(), |tx| {
        tx.create(MODEL, vals! { "name" => "안부", "owner_id" => kim })
    })?;
    Ok(Post { app, kim, letter })
}

fn said(browser: &Browser, surface: &str, path: &str) -> String {
    let said = browser.data(surface, path);
    said.as_str().unwrap_or("").to_string()
}

#[test]
fn a_queue_can_ask_before_it_acts() -> Res<()> {
    let post = post()?;
    let mut browser = Browser::of(&post.app, post.kim)?;
    let row = post.letter.to_string();
    let press = [("id", row.as_str()), ("action", "answer")];
    browser.press("main", "queue", "onAction", &press)?;
    assert!(browser.has("dialog"));

    browser.press("dialog", "run_answer", "action", &[])?;
    assert!(!said(&browser, "dialog", "/errors/answer").is_empty());
    browser.put("dialog", "/answers/answer", Json::from("싫다"));
    browser.press("dialog", "run_answer", "action", &[])?;
    let refused = said(&browser, "dialog", "/notice");
    assert_eq!(refused, "더 부드럽게 적으십시오.");
    assert_eq!(stored(&post.app, MODEL, post.letter, "answer")?, "");

    browser.put("dialog", "/answers/answer", Json::from("좋다"));
    browser.press("dialog", "run_answer", "action", &[])?;
    assert!(!browser.has("dialog"));
    assert_eq!(browser.location(), "home");
    assert_eq!(browser.notice(), "답장했습니다.");
    assert_eq!(stored(&post.app, MODEL, post.letter, "answer")?, "좋다");
    browser.save(env!("CARGO_TARGET_TMPDIR"), "queue_dialog")
}

#[test]
fn who_gives_a_record_away_goes_back_to_where_he_came_from() -> Res<()> {
    for (from, back) in [
        ("?from=letters.letter", "list/letters.letter"),
        ("", "home"),
    ] {
        let post = post()?;
        let mut browser = Browser::of(&post.app, post.kim)?;
        browser.visit(&format!("form/{MODEL}/{}{from}", post.letter))?;
        browser.press("main", "run_hand_over", "action", &[])?;
        assert_eq!(browser.location(), back);
        assert_eq!(browser.notice(), "넘겼습니다.");
    }
    Ok(())
}

#[test]
fn a_session_that_ends_leaves_the_open_form_as_it_was_typed() -> Res<()> {
    let post = post()?;
    let mut browser = Browser::of(&post.app, post.kim)?;
    let place = format!("form/{MODEL}/{}", post.letter);
    browser.visit(&place)?;
    browser.press("main", "edit", "action", &[])?;
    browser.put("main", "/draft/name", Json::from("긴 안부"));
    let form = browser.data("main", "");

    browser.lose_session();
    browser.press("main", "save", "action", &[])?;
    assert_eq!(browser.status, 401);
    assert_eq!(browser.data("main", ""), form);
    assert_eq!(stored(&post.app, MODEL, post.letter, "name")?, "안부");

    let typed = [("login", "kim"), ("password", "kimkim")];
    browser.press("dialog", "card", "onLogin", &typed)?;
    assert!(!browser.has("dialog"));
    assert_eq!(browser.data("main", ""), form);
    browser.press("main", "save", "action", &[])?;
    assert_eq!(browser.notice(), "저장했습니다.");
    assert_eq!(stored(&post.app, MODEL, post.letter, "name")?, "긴 안부");
    Ok(())
}

/// The screen stays for whoever logs in, since the server can't know who was there. His rights count from then on.
#[test]
fn another_person_who_logs_in_there_cannot_save_the_form() -> Res<()> {
    let post = post()?;
    user(&post.app, "lee", &["base.user"])?;
    let mut browser = Browser::of(&post.app, post.kim)?;
    browser.visit(&format!("form/{MODEL}/{}", post.letter))?;
    browser.press("main", "edit", "action", &[])?;
    browser.put("main", "/draft/name", Json::from("긴 안부"));
    browser.lose_session();
    browser.press("main", "save", "action", &[])?;
    let typed = [("login", "lee"), ("password", "leelee")];
    browser.press("dialog", "card", "onLogin", &typed)?;
    assert_eq!(said(&browser, "shell", "/user"), "lee");
    browser.press("main", "save", "action", &[])?;
    let refused = said(&browser, "main", "/notice");
    assert_eq!(refused, mui::shell::errors::GONE);
    assert_eq!(stored(&post.app, MODEL, post.letter, "name")?, "안부");
    Ok(())
}

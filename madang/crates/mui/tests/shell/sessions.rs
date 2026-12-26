//! Logins, sessions that end, and requests that come twice.

use crate::office::{OFFICE, find, office, stored};
use mbase::{Clock, DateTime, Json, Res};
use mhttp::{Method, Request, SessionRules};
use mkernel::*;
use mui::testing::{Browser, HASH_ROUNDS, user};
use mui::{App, Elsewhere, Module, Rules, declare, password};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

const OUT: &str = env!("CARGO_TARGET_TMPDIR");
const MANY: &str = "로그인 시도가 많습니다.";

fn enter(browser: &mut Browser, login: &str, password: &str) -> Res<String> {
    let typed = [("login", login), ("password", password)];
    if browser.has("dialog") {
        browser.press("dialog", "card", "onLogin", &typed)?;
        let said = browser.data("dialog", "/notice");
        return Ok(said.as_str().unwrap_or("").to_string());
    }
    browser.press("main", "root", "onLogin", &typed)?;
    let said = browser.data("main", "/notice");
    Ok(said.as_str().unwrap_or("").to_string())
}

#[test]
fn guessing_gets_slower_and_the_right_password_does_not_help() -> Res<()> {
    let office = office()?;
    let mut browser = Browser::new(&office.app);
    browser.start()?;
    for _ in 0..5 {
        let said = enter(&mut browser, "clerk", "guess")?;
        assert_eq!(said, "계정이나 비밀번호가 맞지 않습니다.");
    }
    assert!(enter(&mut browser, "clerk", "guess")?.starts_with(MANY));
    assert!(enter(&mut browser, "clerk", "clerkclerk")?.starts_with(MANY));
    // Spaces don't make it another account.
    assert!(enter(&mut browser, " clerk ", "guess")?.starts_with(MANY));
    // Others aren't kept out.
    assert_eq!(enter(&mut browser, "boss", "bossboss")?, "");
    assert!(browser.has("shell"));
    browser.save(OUT, "throttled")
}

#[test]
fn the_dialog_for_an_ended_session_is_throttled_too() -> Res<()> {
    let office = office()?;
    let mut browser = Browser::of(&office.app, office.clerk)?;
    browser.lose_session();
    browser.visit("home")?;
    assert_eq!(browser.status, 401);
    for _ in 0..5 {
        let said = enter(&mut browser, "clerk", "guess")?;
        assert_eq!(said, "계정이나 비밀번호가 맞지 않습니다.");
    }
    assert!(enter(&mut browser, "clerk", "clerkclerk")?.starts_with(MANY));
    assert!(browser.has("main") && browser.has("shell"));
    browser.save(OUT, "throttled_dialog")
}

#[test]
fn nobody_is_the_system_even_with_a_password() -> Res<()> {
    let office = office()?;
    let hash = password::hash("machine-password", HASH_ROUNDS)?;
    let login = office.app.run(&Ctx::system(), |tx| {
        let system = tx.uid();
        tx.write(
            "res.users",
            &[system],
            vals! { "password" => hash.as_str() },
        )?;
        tx.text("res.users", system, "login")
    })?;
    let mut browser = Browser::new(&office.app);
    browser.start()?;
    let said = enter(&mut browser, &login, "machine-password")?;
    assert_eq!(said, "계정이나 비밀번호가 맞지 않습니다.");
    Ok(())
}

#[test]
fn a_new_password_ends_the_sessions_of_the_old_one() -> Res<()> {
    let office = office()?;
    let app = &office.app;
    let mut browser = Browser::of(app, office.clerk)?;
    let mut other = Browser::of(app, office.boss)?;
    let hash = password::hash("another one", HASH_ROUNDS)?;
    app.run(&Ctx::system(), |tx| {
        tx.write(
            "res.users",
            &[office.clerk],
            vals! { "password" => hash.as_str() },
        )
    })?;
    browser.visit("home")?;
    assert_eq!(browser.status, 401);
    assert!(browser.has("dialog"));
    other.visit("home")?;
    assert_eq!(other.status, 200);
    assert_eq!(enter(&mut browser, "clerk", "another one")?, "");
    browser.visit("home")?;
    assert_eq!(browser.status, 200);
    Ok(())
}

#[test]
fn an_archived_user_is_out_at_once_and_nothing_is_done() -> Res<()> {
    let office = office()?;
    let app = &office.app;
    let mut browser = Browser::of(app, office.clerk)?;
    app.run(&Ctx::system(), |tx| {
        tx.write("res.users", &[office.clerk], vals! { "active" => false })
    })?;
    let id = find(app, "office.order", "X1")?;
    let row = id.to_string();
    let press = [("id", row.as_str()), ("action", "finish")];
    browser.press("main", "queue_2", "onAction", &press)?;
    assert_eq!(browser.status, 401);
    assert_eq!(stored(app, "office.order", id, "state")?, "open");
    browser.start()?;
    assert!(!browser.has("shell"));
    Ok(())
}

#[test]
fn a_session_ends_after_a_while_without_use() -> Res<()> {
    let start = DateTime::from_secs(1_798_070_400)?;
    let clock = Clock::fixed(start);
    let (registry, views) = mui::declare(&[crate::office::OFFICE])?;
    let db = Db::in_memory(registry, Clock::fixed(start))?;
    let rules = Rules {
        sessions: SessionRules {
            idle_secs: 0,
            ..SessionRules::default()
        },
        hash_rounds: HASH_ROUNDS,
        ..Rules::default()
    };
    let app = App::new(db, views, clock, rules);
    let clerk = user(&app, "clerk", &["office.clerk"])?;
    let mut browser = Browser::of(&app, clerk)?;
    // It was over at once: the start has shown the login.
    assert!(browser.has("main") && !browser.has("shell"));
    browser.visit("home")?;
    assert_eq!(browser.status, 401);
    Ok(())
}

fn action(name: &str, context: Json) -> Json {
    let action = Json::obj(vec![("name", Json::from(name)), ("context", context)]);
    Json::obj(vec![("action", action)])
}

fn finish(id: i64) -> Json {
    let context = Json::obj(vec![
        ("here", Json::from("home")),
        ("queue", Json::from("finish")),
        ("id", Json::from(id.to_string())),
        ("action", Json::from("finish")),
    ]);
    action("record.action", context)
}

#[test]
fn a_repeated_request_acts_once_and_gets_the_first_answer() -> Res<()> {
    let office = office()?;
    let app = &office.app;
    let id = find(app, "office.order", "X1")?;
    let mut browser = Browser::of(app, office.clerk)?;
    let first = browser.post_as("same", vec![finish(id)])?;
    app.run(&Ctx::system(), |tx| {
        tx.write("office.order", &[id], vals! { "state" => "open" })
    })?;
    // Looking around in between doesn't push the answer out.
    for number in 0..40 {
        let home = Json::obj(vec![("location", Json::from("home"))]);
        browser.post_as(&format!("look{number}"), vec![action("nav.open", home)])?;
    }
    assert_eq!(browser.post_as("same", vec![finish(id)])?, first);
    assert_eq!(stored(app, "office.order", id, "state")?, "open");
    // The number of another session means nothing here.
    let mut other = Browser::of(app, office.clerk)?;
    other.post_as("same", vec![finish(id)])?;
    assert_eq!(stored(app, "office.order", id, "state")?, "done");
    Ok(())
}

#[test]
fn a_request_that_comes_twice_at_the_same_time_acts_once() -> Res<()> {
    let office = office()?;
    let app = &office.app;
    let book = app.run(&Ctx::system(), |tx| {
        tx.create("office.task", vals! { "name" => "한 번" })
    })?;
    let cookie = app.open_session(office.boss)?;
    let context = Json::obj(vec![
        ("here", Json::from("home")),
        ("queue", Json::from("tasks")),
        ("id", Json::from(book.to_string())),
        ("action", Json::from("done")),
    ]);
    let body = Json::obj(vec![
        (
            "messages",
            Json::Arr(vec![action("record.action", context)]),
        ),
        ("metadata", Json::obj(vec![("rid", Json::from("twice"))])),
    ]);
    let body = body.to_string();
    let answers: Vec<Vec<u8>> = thread::scope(|scope| {
        let send = || {
            let mut request = Request::new(Method::Post, "/a2ui", &body);
            request.headers.add("Cookie", &cookie);
            app.respond(&request).body().to_vec()
        };
        let running: Vec<_> = (0..4).map(|_| scope.spawn(send)).collect();
        running.into_iter().map(|it| it.join().unwrap()).collect()
    });
    assert!(answers.windows(2).all(|pair| pair[0] == pair[1]));
    Ok(())
}

/// A login that takes a moment, as the real ones do.
fn slow_app(modules: &[Module], max_hashing: usize) -> Res<App> {
    let now = DateTime::from_secs(1_798_070_400)?;
    let (registry, views) = mui::declare(modules)?;
    let db = Db::in_memory(registry, Clock::fixed(now))?;
    let rules = Rules {
        hash_rounds: 30_000,
        max_hashing,
        ..Rules::default()
    };
    Ok(App::new(db, views, Clock::fixed(now), rules))
}

fn try_login(app: &App, login: &str) -> Res<String> {
    let mut browser = Browser::new(app);
    browser.start()?;
    enter(&mut browser, login, "guess")
}

#[test]
fn the_database_is_free_while_passwords_are_checked() -> Res<()> {
    let app = slow_app(&[crate::office::OFFICE], 1)?;
    let is_busy = |said: &str| said.starts_with("지금 로그인이 많습니다.");
    let is_over = AtomicBool::new(false);
    let mut refused = 0;
    let mut worked = 0;
    let mut checked = 0;
    thread::scope(|scope| {
        scope.spawn(|| {
            for _ in 0..5 {
                while is_busy(&try_login(&app, "first").unwrap()) {}
            }
            is_over.store(true, Ordering::SeqCst);
        });
        while !is_over.load(Ordering::SeqCst) {
            let read = app.run(&Ctx::system(), |tx| tx.count("res.users", Domain::All));
            worked += usize::from(read.is_ok());
            // Another login doesn't wait for the first one.
            if is_busy(&try_login(&app, &format!("other{checked}")).unwrap()) {
                refused += 1;
            } else {
                checked += 1;
            }
        }
    });
    assert!(refused > 5 && worked > 5, "{refused} {worked} {checked}");
    // Being refused doesn't count as a wrong password.
    let said = try_login(&app, &format!("other{checked}"))?;
    assert_eq!(said, "계정이나 비밀번호가 맞지 않습니다.");
    Ok(())
}

/// Two channels with one administrator, who is a clerk as well.
fn two_channels() -> Res<(crate::office::Office, App, i64)> {
    let office = office()?;
    let admin = office.app.admin();
    let root = user(&office.app, "root", &["base.system", "office.clerk"])?;
    Ok((office, admin, root))
}

#[test]
fn a_session_of_one_channel_is_none_in_the_other() -> Res<()> {
    let (office, admin, root) = two_channels()?;
    for (own, other) in [(&office.app, &admin), (&admin, &office.app)] {
        let cookie = own.open_session(root)?;
        let (name, token) = cookie.split_once('=').unwrap();
        let other_cookie = other.open_session(root)?;
        let (other_name, _) = other_cookie.split_once('=').unwrap();
        assert_ne!(name, other_name);
        // A browser sends both to both ports. Under the other name the token is worth nothing either.
        for (cookie, enters_own, enters_other) in [
            (cookie.clone(), true, false),
            (format!("{other_name}={token}"), false, false),
            (format!("{cookie}; {other_cookie}"), true, true),
        ] {
            for (app, enters) in [(own, enters_own), (other, enters_other)] {
                let body = r#"{"messages":[],"metadata":{"rid":"a"}}"#;
                let mut request = Request::new(Method::Post, "/a2ui", body);
                request.headers.add("Cookie", &cookie);
                let answer = String::from_utf8_lossy(app.respond(&request).body()).to_string();
                assert_eq!(answer.contains("AppShell"), enters, "{cookie}");
            }
        }
    }
    Ok(())
}

#[test]
fn the_administration_does_not_say_whose_password_was_right() -> Res<()> {
    let (_office, admin, _) = two_channels()?;
    let mut browser = Browser::new(&admin);
    browser.start()?;
    let wrong = enter(&mut browser, "clerk", "guess")?;
    let right = enter(&mut browser, "clerk", "clerkclerk")?;
    assert_eq!(wrong, "계정이나 비밀번호가 맞지 않습니다.");
    assert_eq!(right, wrong);
    assert_eq!(enter(&mut browser, "root", "rootroot")?, "");
    assert!(browser.has("shell"));
    Ok(())
}

#[test]
fn guesses_at_both_channels_are_counted_together() -> Res<()> {
    let (office, admin, _) = two_channels()?;
    let mut one = Browser::new(&office.app);
    let mut other = Browser::new(&admin);
    one.start()?;
    other.start()?;
    for _ in 0..3 {
        enter(&mut one, "root", "guess")?;
    }
    for _ in 0..2 {
        enter(&mut other, "root", "guess")?;
    }
    assert!(enter(&mut one, "root", "rootroot")?.starts_with(MANY));
    assert!(enter(&mut other, "root", "rootroot")?.starts_with(MANY));
    Ok(())
}

#[test]
fn a_new_password_ends_the_sessions_at_both_channels() -> Res<()> {
    let (office, admin, root) = two_channels()?;
    let mut one = Browser::of(&office.app, root)?;
    let mut other = Browser::of(&admin, root)?;
    let hash = password::hash("another one", HASH_ROUNDS)?;
    office.app.run(&Ctx::system(), |tx| {
        tx.set("res.users", root, "password", hash.as_str())
    })?;
    for browser in [&mut one, &mut other] {
        browser.visit("home")?;
        assert_eq!(browser.status, 401);
    }
    Ok(())
}

#[test]
fn without_the_group_only_the_session_of_the_administration_ends() -> Res<()> {
    let (office, admin, root) = two_channels()?;
    let mut one = Browser::of(&office.app, root)?;
    let mut other = Browser::of(&admin, root)?;
    office.app.run(&Ctx::system(), |tx| {
        let system = tx.xid("group/base.system")?;
        tx.set("res.users", root, "group_ids", vec![Cmd::Unlink(system)])
    })?;
    other.visit("home")?;
    assert_eq!(other.status, 401);
    one.visit("home")?;
    assert_eq!(one.status, 200);
    Ok(())
}

/// Whoever can't enter the administration needn't know where it is.
#[test]
fn only_an_administrator_is_shown_the_way_to_the_other_channel() -> Res<()> {
    let (registry, mut channels) = declare(&[OFFICE])?;
    let way = |label: &str, url: &str| {
        Some(Elsewhere {
            label: label.to_string(),
            url: url.to_string(),
        })
    };
    channels.office.elsewhere = way("관리 창구로", "http://admin.example/");
    channels.admin.elsewhere = way("업무 창구로", "http://office.example/");
    let now = DateTime::from_secs(1_798_070_400)?;
    let clock = || Clock::fixed(now);
    let rules = Rules {
        hash_rounds: HASH_ROUNDS,
        ..Rules::default()
    };
    let app = App::new(Db::in_memory(registry, clock())?, channels, clock(), rules);
    let admin = app.admin();
    let root = user(&app, "root", &["base.system", "office.clerk"])?;
    let clerk = user(&app, "clerk", &["office.clerk"])?;
    let shown = |app: &App, user: i64| -> Res<String> {
        let mut browser = Browser::of(app, user)?;
        browser.visit("home")?;
        Ok(browser.data("shell", "/elsewhere").to_string())
    };
    assert_eq!(shown(&app, root)?, "\"http://admin.example/\"");
    assert_eq!(shown(&admin, root)?, "\"http://office.example/\"");
    assert_eq!(shown(&app, clerk)?, "\"\"");
    Ok(())
}

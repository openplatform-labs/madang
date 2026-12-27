//! The program that reads a directory calls the administration. What it may do depends on its token alone.

use app_hr::directory::{self, MODEL, RUN};
use mbase::{Json, Res};
use mhttp::{Method, Request, StopFlag};
use mkernel::*;
use mprogram::serve::answer;
use mprogram::standard;
use mui::App;
use mui::testing::open;
use std::net::{IpAddr, Ipv4Addr};

struct House {
    office: App,
    admin: App,
    /// The administrator.
    root: i64,
    directory: i64,
    token: String,
}

fn house() -> Res<House> {
    let office = open(standard::MODULES)?;
    let admin = office.admin();
    let root = office.run(&Ctx::system(), |tx| tx.xid("base.admin"))?;
    let mut house = House {
        office,
        admin,
        root,
        directory: 0,
        token: String::new(),
    };
    (house.directory, house.token) = house.connect("본사")?;
    Ok(house)
}

impl House {
    fn connect(&self, name: &str) -> Res<(i64, String)> {
        let directory = self.admin.run(&Ctx::admin(self.root), |tx| {
            let vals = vals! { "name" => name, "account_group" => "g-users" };
            tx.create(MODEL, vals)
        })?;
        Ok((directory, self.make(directory, "new_token")?))
    }

    fn make(&self, directory: i64, action: &str) -> Res<String> {
        self.admin.run(&Ctx::admin(self.root), |tx| {
            match tx.run_action(MODEL, action, &[directory], &vals! {})? {
                Outcome::Dialog { args, .. } => Ok(args.text("token")),
                other => panic!("{other:?}"),
            }
        })
    }

    fn call(&self, path: &str, body: &str) -> (u16, Json) {
        call(&self.admin, &self.token, path, body)
    }

    fn begin(&self) -> i64 {
        let (status, answer) = self.call("begin", "{}");
        assert_eq!(status, 200, "{answer:?}");
        answer.int("run").unwrap()
    }

    fn count(&self, model: &str) -> usize {
        let count = |tx: &mut Tx| tx.count(model, Domain::All);
        self.office.run(&Ctx::system(), count).unwrap()
    }
}

fn request(token: &str, path: &str, body: &str) -> Request {
    let mut request = Request::new(Method::Post, &format!("/api/directory/{path}"), body);
    if !token.is_empty() {
        let value = format!("Bearer {token}");
        request.headers.add("Authorization", &value);
    }
    request
}

fn call(app: &App, token: &str, path: &str, body: &str) -> (u16, Json) {
    let response = answer(app, &request(token, path, body), &StopFlag::new(), None);
    let text = String::from_utf8_lossy(response.body()).to_string();
    let body = Json::parse(&text).unwrap_or(Json::Null);
    (response.status(), body)
}

const PEOPLE: &str = r#"[{"id":"id-1","login":"Kim","name":"김모의","active":true},
    {"id":"id-2","login":"lee","name":"이모의","active":true}]"#;

fn people(run: i64) -> String {
    format!(r#"{{"run":{run},"part":0,"rows":{PEOPLE}}}"#)
}

fn groups(run: i64) -> String {
    format!(r#"{{"run":{run},"part":0,"rows":[{{"id":"g-users","members":["id-1"]}}]}}"#)
}

fn end(run: i64, more: &str) -> String {
    format!(r#"{{"run":{run},"people":2,"groups":1{more}}}"#)
}

#[test]
fn everything_is_sent_and_an_administrator_decides() -> Res<()> {
    let house = house()?;
    let (status, answer) = house.call("begin", "{}");
    assert_eq!(status, 200);
    assert_eq!(answer.arr("groups")?, [Json::from("g-users")]);
    let run = answer.int("run")?;
    // Sent twice, as after an answer that got lost, counts once.
    for _ in 0..2 {
        assert_eq!(house.call("people", &people(run)).0, 200);
        assert_eq!(house.call("groups", &groups(run)).0, 200);
    }
    let (status, answer) = house.call("finish", &end(run, ""));
    assert_eq!((status, answer.str("end")?), (200, "waiting"));
    assert_eq!(house.count("hr.employee"), 0);
    // It is over, so the same number opens nothing any more.
    for (path, body) in [
        ("people", people(run)),
        ("groups", groups(run)),
        ("finish", end(run, "")),
    ] {
        assert_eq!(house.call(path, &body).0, 409, "{path}");
    }
    house.admin.run(&Ctx::admin(house.root), |tx| {
        tx.run_action(RUN, "approve", &[run], &vals! {})
    })?;
    assert_eq!(house.count("hr.employee"), 2);
    let run = house.begin();
    house.call("people", &people(run));
    house.call("groups", &groups(run));
    let (_, answer) = house.call("finish", &end(run, ""));
    assert_eq!(answer.str("end")?, "same");
    Ok(())
}

#[test]
fn a_look_changes_nothing() -> Res<()> {
    let house = house()?;
    let run = house.begin();
    house.call("people", &people(run));
    house.call("groups", &groups(run));
    // A slip in the word must not turn a look into the real thing.
    let (status, _) = house.call("finish", &end(run, r#","dry_run":"yes""#));
    assert_eq!(status, 422);
    let (status, answer) = house.call("finish", &end(run, r#","dry_run":true"#));
    assert_eq!(status, 200);
    let plan = answer.get("plan").unwrap().to_string();
    assert!(plan.contains("김모의") && plan.contains("첫"), "{plan}");
    assert_eq!((house.count(RUN), house.count("hr.employee")), (0, 0));
    Ok(())
}

#[test]
fn what_got_lost_on_the_way_is_not_used() -> Res<()> {
    let house = house()?;
    let run = house.begin();
    house.call("people", &people(run));
    let (status, answer) = house.call("finish", &end(run, ""));
    assert_eq!((status, answer.str("end")?), (200, "broken"));
    assert!(answer.str("reason")?.contains("그룹 1개"), "{answer:?}");
    // One that never ended is forgotten by the next.
    let lost = house.begin();
    let next = house.begin();
    assert_eq!(house.call("people", &people(lost)).0, 409);
    assert_eq!(house.call("people", &people(next)).0, 200);
    assert_eq!(house.count(RUN), 1);
    Ok(())
}

#[test]
fn only_the_token_opens_it() -> Res<()> {
    let house = house()?;
    let status = |app: &App, token: &str| call(app, token, "begin", "{}").0;
    let mut cut = house.token.clone();
    cut.pop();
    let zeros = format!("madang_{}_{}", house.directory, "0".repeat(64));
    let nowhere = format!("madang_999_{}", "0".repeat(64));
    for wrong in ["", "madang", &cut, &zeros, &nowhere] {
        assert_eq!(status(&house.admin, wrong), 401, "{wrong}");
    }
    // Not at the office, where it looks as if there were nothing.
    assert_eq!(status(&house.office, &house.token), 404);
    // An administrator who is logged in is no program.
    let mut request = request("", "begin", "{}");
    let cookie = house.admin.open_session(house.root)?;
    request.headers.add("Cookie", &cookie);
    assert_eq!(
        answer(&house.admin, &request, &StopFlag::new(), None).status(),
        401
    );
    // And the token is no login.
    let start = r#"{"messages":[],"metadata":{"rid":"r"}}"#;
    let mut request = Request::new(Method::Post, "/a2ui", start);
    let value = format!("Bearer {}", house.token);
    request.headers.add("Authorization", &value);
    let told = answer(&house.admin, &request, &StopFlag::new(), None);
    assert!(!String::from_utf8_lossy(told.body()).contains("AppShell"));
    assert_eq!(status(&house.admin, &house.token), 200);
    let other = call(&house.admin, &house.token, "users", "{}").0;
    assert_eq!(other, 404);
    Ok(())
}

#[test]
fn a_new_token_ends_the_old_one_at_once() -> Res<()> {
    let mut house = house()?;
    let old = house.token.clone();
    let run = house.begin();
    house.token = house.make(house.directory, "renew_token")?;
    assert_eq!(call(&house.admin, &old, "begin", "{}").0, 401);
    // What the old one was sending isn't ended by the new one.
    assert_eq!(house.call("people", &people(run)).0, 409);
    house.begin();
    house.admin.run(&Ctx::admin(house.root), |tx| {
        tx.run_action(MODEL, "drop_token", &[house.directory], &vals! {})
    })?;
    assert_eq!(house.call("begin", "{}").0, 401);
    Ok(())
}

#[test]
fn one_directory_learns_nothing_of_another() -> Res<()> {
    let house = house()?;
    let (_, other) = house.connect("지사")?;
    let run = house.begin();
    let foreign = |path: &str, body: &str| call(&house.admin, &other, path, body);
    let missing = foreign("people", &people(run + 1000));
    assert_eq!(foreign("people", &people(run)), missing);
    assert_eq!(foreign("finish", &end(run, "")).0, 409);
    // And it doesn't throw the other's away by starting its own.
    assert_eq!(foreign("begin", "{}").0, 200);
    assert_eq!(house.call("people", &people(run)).0, 200);
    Ok(())
}

#[test]
fn guessing_a_token_gets_slow() -> Res<()> {
    let house = house()?;
    let wrong = format!("madang_{}_{}", house.directory, "0".repeat(64));
    let from = |last: u8, token: &str| {
        let mut request = request(token, "begin", "{}");
        request.peer = IpAddr::V4(Ipv4Addr::new(192, 0, 2, last));
        answer(&house.admin, &request, &StopFlag::new(), None).status()
    };
    for _ in 0..5 {
        assert_eq!(from(1, &wrong), 401);
    }
    assert_eq!(from(1, &wrong), 429);
    // The right one is slowed down there too, or the answer would tell that it is right.
    assert_eq!(from(1, &house.token), 429);
    assert_eq!(from(2, &house.token), 200);
    Ok(())
}

#[test]
fn what_cannot_be_read_is_refused_with_a_reason() -> Res<()> {
    let house = house()?;
    let run = house.begin();
    for (path, body) in [
        ("people", "{}".to_string()),
        ("people", format!(r#"{{"run":{run},"part":0}}"#)),
        (
            "people",
            format!(r#"{{"run":{run},"part":0,"rows":[{{}}]}}"#),
        ),
        (
            "finish",
            format!(r#"{{"run":{run},"people":-1,"groups":0}}"#),
        ),
        ("begin", "not json".to_string()),
    ] {
        let (status, answer) = house.call(path, &body);
        assert_eq!(status, 422, "{path} {body}");
        assert!(!answer.str("error")?.is_empty());
    }
    assert_eq!(directory::claimed("madang_7_x"), Some(7));
    assert_eq!(directory::claimed("madang_7_x_y"), None);
    Ok(())
}

/// A program that is put together without the employees.
#[test]
fn without_directories_there_is_nothing_to_call() -> Res<()> {
    let app = open(&[app_base::MODULE])?.admin();
    for path in ["begin", "people", "groups", "finish"] {
        assert_eq!(call(&app, "1.token", path, "{}").0, 404, "{path}");
    }
    Ok(())
}

//! A connector that only pretends calls the port for connections, over a socket.

use mbase::platform::{lock, spawn_named};
use mbase::{Error, Json, Res};
use mhttp::{Assets, Method, Request, Server, StopFlag};
use mkernel::*;
use mprogram::config::{Wish, read};
use mprogram::connect::answer;
use mprogram::{first_start, serve};
use mui::App;
use mui::testing::{open, user};
use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::path::Path;
use std::sync::{Arc, Mutex};

use crate::letters::{self, CASE, MANY};

struct House {
    app: App,
    token: String,
    clerk: i64,
}

fn house() -> Res<House> {
    let app = open(&[app_base::MODULE, letters::MODULE])?;
    let token = app.run(&Ctx::system(), letters::load)?;
    let clerk = user(&app, "clerk", &["base.user"])?;
    Ok(House {
        app: app.admin(),
        token,
        clerk,
    })
}

impl House {
    fn call(&self, path: &str, body: &str) -> (u16, Json) {
        self.call_after(path, body, NOTHING)
    }

    /// As a connector that says this of what it has done.
    fn call_after(&self, path: &str, body: &str, last: &str) -> (u16, Json) {
        let body = after(body, last);
        let response = answer(&self.app, &request(&self.token, path, &body));
        let text = String::from_utf8_lossy(response.body()).to_string();
        (response.status(), Json::parse(&text).unwrap_or(Json::Null))
    }

    fn write_letters(&self) -> Res<()> {
        self.app.run(&Ctx::user(self.clerk), |tx| {
            tx.run_action(CASE, "send_many", &[1], &vals! {})
                .map(|_| ())
        })
    }

    fn count(&self, model: &str) -> usize {
        let count = |tx: &mut Tx| tx.count(model, Domain::All);
        self.app.run(&Ctx::system(), count).unwrap()
    }
}

fn request(token: &str, path: &str, body: &str) -> Request {
    let mut request = Request::new(Method::Post, path, body);
    if !token.is_empty() {
        let value = format!("Bearer {token}");
        request.headers.add("Authorization", &value);
    }
    request
}

/// Of a connector that has done nothing yet.
const NOTHING: &str = r#"{"out":null,"in":null}"#;

fn after(body: &str, last: &str) -> String {
    match body {
        "{}" => format!(r#"{{"last":{last}}}"#),
        _ => body.replacen('{', &format!(r#"{{"last":{last},"#), 1),
    }
}

fn wish(key: &str) -> String {
    format!(
        r#"{{"key":"{key}","parts":{{"sender":"kim@example.com","subject":"문의","body":"첫 줄\n둘째 줄"}}}}"#
    )
}

fn end(message: &Json, word: &str) -> Res<String> {
    Ok(Json::obj(vec![
        ("no", Json::from(message.int("no")?)),
        ("mark", Json::from(message.str("mark")?)),
        ("attempt", Json::from(message.int("attempt")?)),
        ("end", Json::from(word)),
    ])
    .to_string())
}

/// The first administrator is somebody with an office like everybody else.
#[test]
fn an_administrator_writes_as_a_person() -> Res<()> {
    let house = house()?;
    let root = house.app.run(&Ctx::system(), |tx| tx.xid("base.admin"))?;
    house.app.run(&Ctx::user(root), |tx| {
        tx.run_action(CASE, "send_many", &[1], &vals! {})
            .map(|_| ())
    })?;
    assert_eq!(house.count("mail.outbox"), MANY);
    Ok(())
}

/// With the buttons of the administration, and by nobody else.
#[test]
fn an_administrator_changes_and_ends_the_token() -> Res<()> {
    let mut house = house()?;
    let old = house.token.clone();
    let root = house.app.run(&Ctx::system(), |tx| tx.xid("base.admin"))?;
    let press = |who: &Ctx, name: &str| {
        house.app.run(who, |tx| {
            tx.run_action("ir.connection", name, &[1], &vals! {})
        })
    };
    let Outcome::Dialog { args, .. } = press(&Ctx::admin(root), "renew_token")? else {
        panic!("no dialog");
    };
    for who in [Ctx::user(house.clerk), Ctx::user(root)] {
        for name in ["renew_token", "drop_token"] {
            assert!(matches!(press(&who, name), Err(Error::Access(_))), "{name}");
        }
        let straight = house.app.run(&who, |tx| tx.new_token(1));
        assert!(matches!(straight, Err(Error::Access(_))), "{straight:?}");
    }
    house.token = args.text("token");
    assert_eq!(house.call(TAKE, "{}").0, 200);
    assert_eq!(
        answer(&house.app, &request(&old, TAKE, &after("{}", NOTHING))).status(),
        401
    );
    house.app.run(&Ctx::admin(root), |tx| {
        tx.run_action("ir.connection", "drop_token", &[1], &vals! {})
            .map(|_| ())
    })?;
    assert_eq!(house.call(TAKE, "{}").0, 401);
    Ok(())
}

/// The account of a connection is nobody, whatever its groups are.
#[test]
fn a_connection_is_not_the_last_administrator() -> Res<()> {
    let house = house()?;
    let result = house.app.run(&Ctx::system(), |tx| {
        let account = tx.link("ir.connection", 1, "user_id")?.unwrap();
        let system = tx.xid("group/base.system")?;
        tx.write(
            "res.users",
            &[account],
            vals! { "group_ids" => vec![system] },
        )?;
        let root = tx.xid("base.admin")?;
        tx.set("res.users", root, "active", false)
    });
    assert!(matches!(result, Err(Error::Invalid(_))), "{result:?}");
    Ok(())
}

/// The people of the demo get a password, and the connection of the demo none.
#[test]
fn a_demo_can_have_a_connection() -> Res<()> {
    let app = open(&[app_base::MODULE, letters::MODULE])?;
    let load: mprogram::Demo = |tx| letters::load(tx).map(|_| ());
    first_start::prepare(&app, Path::new("/nowhere"), Some("long enough"), Some(load))?;
    let open = app.run(&Ctx::system(), |tx| {
        let account = tx.link("ir.connection", 1, "user_id")?.unwrap();
        tx.text("res.users", account, "password")
    })?;
    assert_eq!(open, "");
    Ok(())
}

const IN: &str = "/api/in/letters.new";
const TAKE: &str = "/api/out/take";
const DONE: &str = "/api/out/done";
const COMPARE: &str = "/api/out/compare";

#[test]
fn a_letter_comes_in_and_one_goes_out() -> Res<()> {
    let house = house()?;
    let (status, first) = house.call(IN, &wish("m1"));
    assert_eq!((status, first.str("model")?), (200, CASE));
    assert_eq!(house.call(IN, &wish("m1")), (200, first));
    let other = wish("m1").replace("문의", "다른 문의");
    assert_eq!(house.call(IN, &other).0, 409);
    assert_eq!(house.count(CASE), 2);

    assert_eq!(house.call(TAKE, "{}").1.arr("messages")?.len(), 0);
    house.write_letters()?;
    let (status, answer) = house.call(TAKE, "{}");
    let messages = answer.arr("messages")?;
    assert_eq!((status, messages.len()), (200, 10));
    let letter = &messages[0];
    assert_eq!(letter.str("to")?, "reader1@example.com");
    assert_eq!((letter.str("model")?, letter.int("id")?), (CASE, 1));
    assert_eq!(letter.str("until")?, "2026-12-24T00:05:00Z");
    for _ in 0..2 {
        assert_eq!(house.call(DONE, &end(letter, "sent")?).0, 200);
    }
    assert_eq!(house.call(DONE, &end(letter, "failed")?).0, 409);
    // What can never go is over at once. A connector of before says nothing of it, or `false`.
    let is_final = |letter: &Json, word: &str| -> Res<String> {
        Ok(end(letter, "failed")?.replacen('{', &format!("{{\"final\":{word},"), 1))
    };
    assert_eq!(house.call(DONE, &is_final(&messages[1], "\"yes\"")?).0, 422);
    assert_eq!(house.call(DONE, &is_final(&messages[1], "true")?).0, 200);
    assert_eq!(house.call(DONE, &is_final(&messages[2], "false")?).0, 200);
    let states = house.app.run(&Ctx::system(), |tx| {
        let state = |tx: &mut Tx, letter: &Json| tx.text("mail.outbox", letter.int("no")?, "state");
        Ok((state(tx, &messages[1])?, state(tx, &messages[2])?))
    })?;
    assert_eq!(
        (states.0.as_str(), states.1.as_str()),
        ("failed", "waiting")
    );
    let foreign = end(letter, "sent")?.replace(letter.str("mark")?, "0000");
    assert_eq!(house.call(DONE, &foreign).0, 409);
    Ok(())
}

#[test]
fn only_the_token_opens_it() -> Res<()> {
    let house = house()?;
    let status =
        |token: &str| answer(&house.app, &request(token, TAKE, &after("{}", NOTHING))).status();
    let mut cut = house.token.clone();
    cut.pop();
    let zeros = format!("madang_c1_{}", "0".repeat(64));
    let nowhere = format!("madang_c999_{}", "0".repeat(64));
    for wrong in ["", "madang", &cut, &zeros, &nowhere] {
        assert_eq!(status(wrong), 401, "{wrong}");
    }
    assert_eq!(status(&house.token), 200);
    // Neither the work nor the administration nor another method is here.
    for path in ["/", "/a2ui", "/api/directory/begin", "/api/out", "/api"] {
        assert_eq!(house.call(path, "{}").0, 404, "{path}");
    }
    let get = Request::new(Method::Get, TAKE, "");
    assert_eq!(answer(&house.app, &get).status(), 404);
    // And these paths are at no other port.
    let request = request(&house.token, TAKE, "{}");
    let told = serve::answer(&house.app, &request, &StopFlag::new(), None);
    assert_ne!(told.status(), 200);
    Ok(())
}

#[test]
fn guessing_a_token_gets_slow() -> Res<()> {
    let house = house()?;
    let wrong = format!("madang_c1_{}", "0".repeat(64));
    let from = |last: u8, token: &str| {
        let mut request = request(token, TAKE, &after("{}", NOTHING));
        request.peer = IpAddr::V4(Ipv4Addr::new(192, 0, 2, last));
        answer(&house.app, &request).status()
    };
    for _ in 0..5 {
        assert_eq!(from(1, &wrong), 401);
    }
    assert_eq!(from(1, &wrong), 429);
    // Whoever has the right one isn't held up by the others.
    for _ in 0..30 {
        assert_eq!(from(1, &house.token), 200);
    }
    assert_eq!(from(1, &wrong), 429);
    Ok(())
}

#[test]
fn what_makes_no_sense_is_refused_with_a_reason() -> Res<()> {
    let house = house()?;
    for (path, body, wanted) in [
        (IN, "not json", 422),
        (IN, "{}", 422),
        (IN, r#"{"key":"m1"}"#, 422),
        (IN, r#"{"key":"m1","parts":{"sender":"a"}}"#, 422),
        ("/api/in/letters.other", r#"{"key":"m1","parts":{}}"#, 403),
        ("/api/in/", r#"{"key":"m1","parts":{}}"#, 403),
        (DONE, "{}", 422),
        (DONE, r#"{"no":1,"mark":"x","attempt":1,"end":"gone"}"#, 422),
        (DONE, r#"{"no":1,"mark":"x","attempt":1,"end":"sent"}"#, 409),
    ] {
        let (status, answer) = house.call(path, body);
        assert_eq!(status, wanted, "{path} {body}");
        assert!(!answer.str("error")?.is_empty());
    }
    assert_eq!(house.count(CASE), 1);
    Ok(())
}

/// What a connector does is in `tests/kernel/backup.rs`. This is what it hears.
#[test]
fn a_connector_that_knows_more_is_stopped_until_somebody_looks() -> Res<()> {
    let house = house()?;
    house.write_letters()?;
    let (_, given) = house.call(TAKE, "{}");
    let letter = &given.arr("messages")?[9];
    let (no, mark) = (letter.int("no")?, letter.str("mark")?);
    let out = |no: i64, attempt: i64| {
        format!(r#"{{"out":{{"no":{no},"mark":"{mark}","attempt":{attempt}}},"in":null}}"#)
    };
    assert_eq!(house.call_after(TAKE, "{}", &out(no, 1)).0, 200);
    let bodies = [
        (IN, wish("m1")),
        (TAKE, "{}".to_string()),
        (DONE, end(letter, "sent")?),
    ];
    // Whoever says nothing of what it has done is told so at once.
    for (path, body) in &bodies {
        for last in [
            "null",
            "{}",
            r#"{"out":null}"#,
            r#"{"out":{"no":1},"in":null}"#,
        ] {
            assert_eq!(house.call_after(path, body, last).0, 422, "{path} {last}");
        }
        let plain = request(&house.token, path, body);
        assert_eq!(answer(&house.app, &plain).status(), 422);
    }
    let compare = format!(r#"{{"sent":[{{"no":{no},"mark":"{mark}"}},{{"no":900,"mark":"x"}}]}}"#);
    assert_eq!(house.call(COMPARE, &compare).0, 422, "it hasn't stopped");
    let later = out(no, 2);
    for (path, body) in &bodies {
        let (status, told) = house.call_after(path, body, &later);
        assert_eq!((status, told.bool("stopped")?), (409, true), "{path}");
    }
    assert_eq!(house.count(CASE), 1);
    let (status, answer) = house.call(COMPARE, &compare);
    assert_eq!((status, answer.int("missing")?), (200, 1));

    let root = house.app.run(&Ctx::system(), |tx| tx.xid("base.admin"))?;
    let told = house.app.run(&Ctx::admin(root), |tx| {
        let log = tx.latest_history("ir.connection", 1, 10)?;
        Ok(log.iter().map(|it| it.body.clone()).collect::<Vec<_>>())
    })?;
    assert!(told[0].contains("이미 간 것 1건") && told[0].contains("사건 #1"));
    assert!(told[0].contains("여기에는 없는 것이 1건"), "{told:?}");
    assert!(!told.concat().contains("reader"), "{told:?}");
    let press = |who: &Ctx| {
        house.app.run(who, |tx| {
            tx.run_action("ir.connection", "reopen", &[1], &vals! {})
        })
    };
    assert!(matches!(
        press(&Ctx::user(house.clerk)),
        Err(Error::Access(_))
    ));
    press(&Ctx::admin(root))?;
    let (status, answer) = house.call_after(TAKE, "{}", &later);
    assert_eq!((status, answer.arr("messages")?.len()), (200, 0));
    Ok(())
}

fn post(to: SocketAddr, token: &str, path: &str, body: &str) -> (u16, Json) {
    let mut stream = TcpStream::connect(to).unwrap();
    let body = after(body, NOTHING);
    let length = body.len();
    let text = format!(
        "POST {path} HTTP/1.1\r\nHost: localhost\r\nX-Madang: 1\r\nContent-Type: application/json\r\n\
         Authorization: Bearer {token}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
    );
    stream.write_all(text.as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let status = answer.split(' ').nth(1).unwrap().parse().unwrap();
    let body = answer.split_once("\r\n\r\n").unwrap().1;
    (status, Json::parse(body).unwrap())
}

/// The same from eight callers at the same time.
fn together<T, F>(work: F) -> Vec<T>
where
    T: Send + 'static,
    F: Fn() -> T + Clone + Send + 'static,
{
    let answers = Arc::new(Mutex::new(Vec::new()));
    let callers: Vec<_> = (0..8)
        .map(|_| {
            let (work, answers) = (work.clone(), Arc::clone(&answers));
            let call = move || {
                let answer = work();
                lock(&answers).push(answer);
            };
            spawn_named("caller", 1024 * 1024, call).unwrap()
        })
        .collect();
    for caller in callers {
        caller.join().unwrap();
    }
    std::mem::take(&mut lock(&answers))
}

#[test]
fn at_the_same_time_everything_still_happens_once() -> Res<()> {
    let house = house()?;
    house.write_letters()?;
    let args = ["--port=0", "--api-port=0"].map(str::to_string);
    let Wish::Serve(config) = read(&args, |_| Ok(None))? else {
        return Err(Error::Bug("no config".to_string()));
    };
    let server = Server::bind(serve::settings(&config.api.unwrap()), Assets::none())?;
    let to = server.address();
    let (stop, app) = (StopFlag::new(), house.app.admin());
    let flag = stop.clone();
    let running = spawn_named("server", 1024 * 1024, move || {
        let answer = move |request: Request| answer(&app, &request);
        server.run(Box::new(answer), &flag).unwrap();
    })?;

    for round in 0..10 {
        let token = house.token.clone();
        let answers = together(move || post(to, &token, IN, &wish(&format!("m{round}"))));
        assert!(answers.iter().all(|it| it.0 == 200 && *it == answers[0]));
    }
    assert_eq!(house.count(CASE), 11);

    let token = house.token.clone();
    let taken = together(move || {
        let mut mine = Vec::new();
        loop {
            let (status, answer) = post(to, &token, TAKE, "{}");
            assert_eq!(status, 200);
            let messages = answer.arr("messages").unwrap();
            if messages.is_empty() {
                return mine;
            }
            for message in messages {
                mine.push(message.int("no").unwrap());
                let done = post(to, &token, DONE, &end(message, "sent").unwrap());
                assert_eq!(done.0, 200);
            }
        }
    });
    let all: Vec<i64> = taken.concat();
    assert_eq!(all.len(), MANY);
    assert_eq!(all.iter().collect::<BTreeSet<_>>().len(), MANY);
    stop.stop();
    let ended = running.join();
    ended.map_err(|_| Error::Bug("the server has failed".to_string()))
}

/// A machine that writes drafts, and a chat, through the port.
#[test]
fn drafts_and_notices_come_through_the_port() -> Res<()> {
    let mut house = house()?;
    let machine = house.app.run(&Ctx::system(), |tx| {
        let user = tx.search("res.users", field("login").eq("clerk"))?;
        tx.write("res.users", &user, vals! { "chat_id" => "U1" })?;
        let tasks = tx.search("ir.task", field("name").eq("draft/text"))?;
        let vals = vals! { "name" => "기계", "task_ids" => tasks };
        let machine = tx.create("ir.connection", vals)?;
        let vals = vals! { "model" => CASE, "what" => "field", "field" => "name" };
        tx.create("ir.outgoing", vals)?;
        tx.new_token(machine)
    })?;
    let carrier = std::mem::replace(&mut house.token, machine);
    assert_eq!(
        house.call("/api/draft/take", "{}").1.to_string(),
        r#"{"draft":null}"#
    );
    let ask = |tx: &mut Tx| tx.ask_draft(CASE, 1, "줄여 줘");
    house.app.run(&Ctx::user(house.clerk), ask)?;
    let (status, body) = house.call("/api/draft/take", "{}");
    assert_eq!(status, 200);
    let draft = body.get("draft").unwrap();
    assert_eq!(draft.str("ask")?, "줄여 줘");
    assert_eq!(draft.arr("fields")?[0].str("text")?, "첫 사건");
    assert!(!body.to_string().contains(CASE), "{body}");
    for (path, body) in [
        ("/api/out/take", "{}"),
        ("/api/out/compare", r#"{"sent":[]}"#),
        ("/api/in/mail.reply", r#"{"key":"k","parts":{}}"#),
    ] {
        assert_eq!(house.call(path, body).0, 403, "{path}");
    }
    let done = |end: &str| {
        let (no, mark) = (draft.int("no").unwrap(), draft.str("mark").unwrap());
        format!(r#"{{"no":{no},"mark":"{mark}","attempt":1,{end}}}"#)
    };
    for wrong in [r#""end":"sent""#, r#""end":"done""#, r#""end":"failed""#] {
        assert_eq!(house.call("/api/draft/done", &done(wrong)).0, 422);
    }
    let end = done(r#""end":"done","text":"한 줄""#);
    for _ in 0..2 {
        assert_eq!(house.call("/api/draft/done", &end).0, 200);
    }
    let other = done(r#""end":"failed","reason":"x","final":true"#);
    assert_eq!(house.call("/api/draft/done", &other).0, 409);

    house.token = carrier;
    assert_eq!(house.call("/api/draft/take", "{}").0, 403);
    let (status, body) = house.call("/api/out/take", "{}");
    assert_eq!(status, 200);
    let notices = body.arr("messages")?;
    assert_eq!(notices.len(), 1, "{body}");
    assert_eq!(notices[0].str("kind")?, "notice");
    assert_eq!(notices[0].str("to")?, "U1");
    assert_eq!(notices[0].str("location")?, format!("form/{CASE}/1"));
    assert_eq!(notices[0].str("body")?, "");
    assert!(!body.to_string().contains("첫 사건"), "{body}");
    Ok(())
}

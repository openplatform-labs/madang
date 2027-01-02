//! The people of two customers at the port of their own, in the invented company with everything that it has.

use app_base::{partner, product};
use app_commerce::evidence::{self, check, watch};
use app_commerce::{channel, key, member, site};
use app_sale::order;
use mbase::platform::{lock, spawn_named};
use mbase::{Clock, DateTime, Error, Json, Res};
use mhttp::{Assets, Method, Request, Server, StopFlag};
use mkernel::*;
use mprogram::commerce::Customers;
use mprogram::config::{Wish, read};
use mprogram::{connect, serve, standard};
use mui::testing::{Browser, HASH_ROUNDS, open, user};
use mui::{App, Rules};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::{Arc, Mutex};

const NOW: i64 = 1_798_070_400;
const PASSWORD: &str = "a-good-password";

struct Market {
    app: App,
    door: Arc<Customers>,
    members: [i64; 2],
    /// The channels of two sites, and what their programs say.
    channels: [i64; 2],
    codes: [String; 2],
    bolt: i64,
}

fn market() -> Res<Market> {
    let app = open(standard::MODULES)?;
    app.run(&Ctx::system(), standard::load_demo)?;
    let (members, channels, codes, bolt) = app.run(&Ctx::system(), |tx| {
        let catalog = tx.create(channel::CATALOG, vals! { "name" => "모두" })?;
        let (mut channels, mut codes) = ([0; 2], [String::new(), String::new()]);
        for (no, name) in ["매장", "딴 매장"].into_iter().enumerate() {
            let vals = vals! { "name" => name, "catalog_ids" => vec![catalog] };
            channels[no] = tx.create(channel::MODEL, vals)?;
            let vals = vals! { "name" => name, "channel_id" => channels[no] };
            let site = tx.create(site::MODEL, vals)?;
            codes[no] = tx.text(site::MODEL, site, "code")?;
        }
        let vals = vals! { "name" => "볼트", "list_price" => 1000 };
        let bolt = tx.create(product::MODEL, vals)?;
        let template = tx.link(product::MODEL, bolt, "template_id")?.unwrap();
        tx.set(product::TEMPLATE, template, channel::CATALOGS, vec![catalog])?;
        let mut members = [0; 2];
        for (place, name) in members.iter_mut().zip(["gap", "eul"]) {
            let vals = vals! { "name" => name, "type" => "company" };
            let company = tx.create(partner::MODEL, vals)?;
            let vals = vals! { "name" => name, "type" => "contact", "parent_id" => company };
            let person = tx.create(partner::MODEL, vals)?;
            let vals = vals! {
                "partner_id" => person, "channel_ids" => vec![channels[0]], "email" => format!("{name}@example.com"),
            };
            *place = tx.create(member::MODEL, vals)?;
        }
        Ok((members, channels, codes, bolt))
    })?;
    let rules = Rules {
        hash_rounds: HASH_ROUNDS,
        ..Rules::default()
    };
    let clock = Clock::fixed(DateTime::from_secs(NOW)?);
    let door = Arc::new(Customers::new(app.admin(), clock, rules));
    Ok(Market {
        app,
        door,
        members,
        channels,
        codes,
        bolt,
    })
}

impl Market {
    fn call(&self, token: &str, path: &str, body: &str) -> (u16, Json) {
        self.call_at(&self.codes[0], token, path, body)
    }

    fn call_at(&self, code: &str, token: &str, path: &str, body: &str) -> (u16, Json) {
        let mut request = Request::new(Method::Post, &format!("/commerce/{path}"), body);
        request.headers.add("X-Madang-Site", code);
        if !token.is_empty() {
            let value = format!("Bearer {token}");
            request.headers.add("Authorization", &value);
        }
        let response = self.door.answer(&request);
        let text = String::from_utf8_lossy(response.body()).to_string();
        (response.status(), Json::parse(&text).unwrap())
    }

    fn invite(&self, who: usize) -> Res<String> {
        let id = self.members[who];
        self.app.run(&Ctx::system(), |tx| member::invite(tx, id))
    }

    fn join(&self, who: usize) -> Res<String> {
        let code = self.invite(who)?;
        let (status, told) = self.call("", "join", &joining(&code, PASSWORD));
        assert_eq!(status, 200);
        Ok(told.str("token")?.to_string())
    }

    fn login(&self, email: &str, password: &str, from: &str) -> (u16, Json) {
        let body = format!(r#"{{"email":"{email}","password":"{password}","from":"{from}"}}"#);
        self.call("", "login", &body)
    }

    /// The mark of a cart with so many bolts, and what it comes to.
    fn cart(&self, token: &str, quantity: i64) -> Res<(String, String)> {
        let (_, told) = self.call(token, "products", r#"{"text":"볼트"}"#);
        let mark = told.path("/rows/0/mark").unwrap().as_str().unwrap();
        let body = format!(r#"{{"lines":[{{"mark":"{mark}","quantity":{quantity}}}]}}"#);
        let cart = self.call(token, "cart", &body).1.str("cart")?.to_string();
        let (_, told) = self.call(token, "cart/total", &format!(r#"{{"cart":"{cart}"}}"#));
        Ok((cart, told.str("total")?.to_string()))
    }
}

fn joining(code: &str, password: &str) -> String {
    format!(r#"{{"code":"{code}","password":"{password}"}}"#)
}

#[test]
fn an_invitation_opens_the_door_and_a_password_keeps_it() -> Res<()> {
    let market = market()?;
    let gap = "gap@example.com";
    // Nobody without an invitation, and nobody hears why.
    let (status, unknown) = market.login("nobody@example.com", PASSWORD, "192.0.2.1");
    assert_eq!(status, 401);
    assert_eq!(
        market.login(gap, PASSWORD, "192.0.2.1"),
        (401, unknown.clone())
    );
    let code = market.invite(0)?;
    assert_eq!(market.call("", "join", &joining(&code, "short")).0, 422);
    let (status, told) = market.call("", "join", &joining(&code, PASSWORD));
    assert_eq!(status, 200);
    let first = told.str("token")?.to_string();
    assert_eq!(
        market.call("", "join", &joining(&code, "another-one")).0,
        401
    );
    assert_eq!(market.call(&first, "me", "{}").1.str("company")?, "gap");

    assert_eq!(market.login(gap, "wrong", "192.0.2.1"), (401, unknown));
    let (status, told) = market.login(" GAP@example.com ", PASSWORD, "192.0.2.1");
    assert_eq!(status, 200);
    let second = told.str("token")?.to_string();
    for token in ["", "x", &first.to_uppercase()] {
        assert_eq!(market.call(token, "me", "{}").0, 401, "{token}");
    }

    // Another password ends the other session.
    let change = |old: &str, new: &str| format!(r#"{{"old":"{old}","new":"{new}"}}"#);
    assert_eq!(
        market
            .call(&second, "password", &change("wrong", "the-next-one"))
            .0,
        422
    );
    assert_eq!(
        market
            .call(&second, "password", &change(PASSWORD, "the-next-one"))
            .0,
        200
    );
    assert_eq!(market.call(&first, "me", "{}").0, 401);
    assert_eq!(market.call(&second, "me", "{}").0, 200);
    assert_eq!(market.login(gap, PASSWORD, "192.0.2.1").0, 401);
    assert_eq!(market.call(&second, "logout", "{}").0, 200);
    assert_eq!(market.call(&second, "me", "{}").0, 401);

    // A new invitation ends everything from before.
    let (_, told) = market.login(gap, "the-next-one", "192.0.2.1");
    let third = told.str("token")?.to_string();
    let code = market.invite(0)?;
    assert_eq!(market.call(&third, "me", "{}").0, 401);
    assert_eq!(market.login(gap, "the-next-one", "192.0.2.1").0, 401);
    assert_eq!(market.call("", "join", &joining(&code, PASSWORD)).0, 200);
    assert_eq!(market.call(&third, "me", "{}").0, 401);
    Ok(())
}

#[test]
fn only_customers_come_in_and_only_here() -> Res<()> {
    let market = market()?;
    let token = market.join(0)?;
    user(&market.app, "clerk", &["base.user"])?;
    // Ours with their own password.
    assert_eq!(market.login("clerk", "clerkclerk", "192.0.2.1").0, 401);
    // Theirs where we work.
    for app in [market.app.admin(), market.app.admin().admin()] {
        let mut browser = Browser::new(&app);
        browser.start()?;
        for login in [
            "gap@example.com",
            &format!("__member_{}__", market.members[0]),
        ] {
            let typed = [("login", login), ("password", PASSWORD)];
            browser.press("main", "root", "onLogin", &typed)?;
            assert!(!browser.has("shell"), "{login}");
        }
    }
    // Nothing else is behind this door.
    for (method, path) in [
        (Method::Get, "/commerce/products"),
        (Method::Get, "/health"),
        (Method::Post, "/a2ui"),
        (Method::Post, "/api/out/take"),
        (Method::Post, "/commerce"),
    ] {
        let mut request = Request::new(method, path, "{}");
        let value = format!("Bearer {token}");
        request.headers.add("Authorization", &value);
        assert_eq!(market.door.answer(&request).status(), 404, "{path}");
    }
    assert_eq!(market.call(&token, "res.partner", "{}").0, 404);
    Ok(())
}

/// Each program in front says whose site it is. That opens nothing, and keeps the customers of one channel out of another.
#[test]
fn a_login_is_good_at_the_site_where_it_was_made() -> Res<()> {
    let market = market()?;
    let [here, there] = &market.codes;
    let login =
        |email: &str, password: &str| format!(r#"{{"email":"{email}","password":"{password}"}}"#);
    // An invitation is not used up at the wrong site.
    let code = market.invite(0)?;
    let joining = joining(&code, PASSWORD);
    let (status, unknown) = market.call_at(there, "", "join", &joining);
    assert_eq!(status, 401);
    let other = joining.replace("madang_i", "madang_x");
    assert_eq!(market.call_at(there, "", "join", &other), (401, unknown));
    assert_eq!(market.call_at(here, "", "join", &joining).0, 200);

    // Right at the other site sounds like wrong here, and like somebody who isn't there.
    let right = market.call_at(there, "", "login", &login("gap@example.com", PASSWORD));
    assert_eq!(right.0, 401);
    for (at, email, password) in [
        (here, "gap@example.com", "wrong-one"),
        (there, "gap@example.com", "wrong-one"),
        (there, "nobody@example.com", PASSWORD),
    ] {
        assert_eq!(
            market.call_at(at, "", "login", &login(email, password)),
            right
        );
    }

    // Somebody in both has a login for each.
    let both = market.channels.to_vec();
    let id = market.members[0];
    market.app.run(&Ctx::system(), |tx| {
        tx.set(member::MODEL, id, "channel_ids", both)
    })?;
    let mut tokens = Vec::new();
    for at in [here, there] {
        let (status, told) = market.call_at(at, "", "login", &login("gap@example.com", PASSWORD));
        assert_eq!(status, 200);
        tokens.push(told.str("token")?.to_string());
    }
    let paths = [
        "me", "products", "orders", "evidence", "keys", "keys/new", "logout", "password",
    ];
    for (at, token) in [
        (there, &tokens[0]),
        (here, &tokens[1]),
        (&String::new(), &tokens[0]),
    ] {
        for path in paths {
            assert_eq!(market.call_at(at, token, path, "{}").0, 401, "{path}");
        }
    }
    // That has ended neither.
    for (at, token) in [(here, &tokens[0]), (there, &tokens[1])] {
        assert_eq!(market.call_at(at, token, "me", "{}").0, 200);
    }
    // Out of one channel, at once, and not out of the other.
    let rest = vec![market.channels[1]];
    market.app.run(&Ctx::system(), |tx| {
        tx.set(member::MODEL, id, "channel_ids", rest)
    })?;
    assert_eq!(market.call_at(here, &tokens[0], "me", "{}").0, 401);
    assert_eq!(market.call_at(there, &tokens[1], "me", "{}").0, 200);
    Ok(())
}

/// Starts the evidence of the company that sells. Gives the token of a connection that keeps the hashes, and of one that may
/// do nothing.
fn keepers(market: &Market) -> Res<[String; 2]> {
    let channel = market.channels[0];
    market.app.run(&Ctx::system(), |tx| {
        let company = tx.link(channel::MODEL, channel, "company_id")?.unwrap();
        let watch = tx.create(watch::MODEL, vals! { "company_id" => company })?;
        tx.run_action(watch::MODEL, "start", &[watch], &Vals::new())?;
        let task = tx.find("ir.task", field("name").eq("serve/evidence"))?;
        let mut tokens = [String::new(), String::new()];
        for (token, tasks) in tokens.iter_mut().zip([vec![task.unwrap()], vec![]]) {
            let vals = vals! { "name" => "증거", "company_id" => company, "task_ids" => tasks };
            let connection = tx.create("ir.connection", vals)?;
            *token = tx.new_token(connection)?;
        }
        Ok(tokens)
    })
}

/// The whole invented company keeps its evidence from its first day on, with refunds and orders that go out in parts.
#[test]
fn a_company_at_work_is_no_alarm() -> Res<()> {
    let app = open(standard::MODULES)?;
    let company = app.run(&Ctx::system(), |tx| {
        let watch = tx.create(watch::MODEL, Vals::new())?;
        tx.run_action(watch::MODEL, "start", &[watch], &Vals::new())?;
        tx.link(watch::MODEL, watch, "company_id")
    })?;
    app.run(&Ctx::system(), standard::load_demo)?;
    let report = app.run(&Ctx::system(), |tx| check::company(tx, company.unwrap()))?;
    assert!(
        report.evidence > 30 && report.troubles == 0,
        "{} {}",
        report.evidence,
        report.troubles
    );
    app.run(&Ctx::system(), |tx| {
        let refunds = field("entry_id.kind").eq("sale_refund");
        let partly = field("backorder_of_id").is_set();
        assert!(tx.count(evidence::MODEL, refunds)? > 0);
        assert!(tx.count("stock.transfer", partly)? > 0);
        Ok(())
    })
}

/// Whoever finds the screen of a customer open can't make themselves somebody who signs for them.
#[test]
fn a_key_takes_the_password_once_more() -> Res<()> {
    let market = market()?;
    let token = market.join(0)?;
    let key = |password: &str| {
        format!(
            r#"{{{password}"algorithm":"ES256","public":"cHVibGlj","credential":"abc","place":"localhost","from":"192.0.2.1"}}"#
        )
    };
    let right = key(&format!(r#""password":"{PASSWORD}","#));
    // The company keeps no evidence yet.
    assert_eq!(market.call(&token, "keys/new", &right).0, 422);
    keepers(&market)?;
    let count = || {
        market
            .app
            .run(&Ctx::system(), |tx| tx.count(key::MODEL, Domain::All))
    };
    for wrong in ["", r#""password":"","#, r#""password":"wrong","#] {
        let status = market.call(&token, "keys/new", &key(wrong)).0;
        assert_eq!(status, 422, "{wrong}");
    }
    assert_eq!(market.call("", "keys/new", &right).0, 401);
    assert_eq!(count()?, 0);
    let (status, told) = market.call(&token, "keys/new", &right);
    assert_eq!((status, told.arr("rows")?.len(), count()?), (200, 1, 1));
    // Another customer doesn't see it, and a guesser is stopped.
    let other = market.join(1)?;
    assert_eq!(
        market.call(&other, "keys", "{}").1.arr("rows")?,
        &[] as &[Json]
    );
    let wrong = key(r#""password":"a guess","#);
    let mut last = 0;
    for _ in 0..200 {
        last = market.call(&token, "keys/new", &wrong).0;
    }
    assert_eq!((last, count()?), (429, 1));
    Ok(())
}

#[test]
fn only_a_connection_that_may_asks_for_the_hashes() -> Res<()> {
    let market = market()?;
    let [keeper, other] = keepers(&market)?;
    let app = market.app.admin();
    let ask = |token: &str, path: &str, body: &str| {
        let mut request = Request::new(Method::Post, path, body);
        request
            .headers
            .add("Authorization", &format!("Bearer {token}"));
        let response = connect::answer(&app, &request);
        let text = String::from_utf8_lossy(response.body()).to_string();
        (response.status(), text)
    };
    let take = "/api/ask/evidence/take";
    let (status, told) = ask(&keeper, take, r#"{"after":0}"#);
    assert_eq!(status, 200, "{told}");
    let heads = Json::parse(&told)?;
    assert!(heads.arr("heads")?.len() > 5, "{told}");
    // Numbers and hashes, and nothing that anybody has bought.
    for secret in ["볼트", "S26", "document", "random"] {
        assert!(!told.contains(secret), "{secret}");
    }
    for (token, path, body, expected) in [
        (&other, take, r#"{"after":0}"#, 403),
        (&"x".to_string(), take, r#"{"after":0}"#, 401),
        (&keeper, take, "{}", 422),
        (&keeper, "/api/ask/evidence/other", "{}", 422),
        (&keeper, "/api/ask/evidence", "{}", 422),
        (&keeper, "/api/ask/nothing/take", "{}", 403),
        (&keeper, "/api/draft/take", "{}", 403),
    ] {
        assert_eq!(ask(token, path, body).0, expected, "{path} {body}");
    }
    // It gets no letters either.
    let none = r#"{"last":{"out":null,"in":null}}"#;
    let (_, told) = ask(&keeper, "/api/out/take", none);
    assert!(!told.contains("subject"), "{told}");
    Ok(())
}

/// Guessing at the door of the customers costs the guesser, and nobody else.
#[test]
fn a_guesser_keeps_nobody_out() -> Res<()> {
    let market = market()?;
    market.join(0)?;
    market.join(1)?;
    user(&market.app, "clerk", &["base.user"])?;
    let mut last = 0;
    for _ in 0..200 {
        last = market.login("gap@example.com", "a guess", "198.51.100.7").0;
    }
    assert_eq!(last, 429);
    assert_eq!(
        market.login("gap@example.com", PASSWORD, "192.0.2.1").0,
        200
    );
    assert_eq!(
        market.login("eul@example.com", PASSWORD, "192.0.2.2").0,
        200
    );
    let mut browser = Browser::new(&market.app);
    browser.start()?;
    let typed = [("login", "clerk"), ("password", "clerkclerk")];
    browser.press("main", "root", "onLogin", &typed)?;
    assert!(browser.has("shell"));
    assert_eq!(
        market.login("gap@example.com", PASSWORD, "no address").0,
        422
    );
    Ok(())
}

fn post(to: SocketAddr, code: &str, token: &str, path: &str, body: &str) -> (u16, String) {
    let mut stream = TcpStream::connect(to).unwrap();
    let length = body.len();
    let text = format!(
        "POST /commerce/{path} HTTP/1.1\r\nHost: localhost\r\nX-Madang: 1\r\nX-Madang-Site: {code}\r\nContent-Type: application/json\r\n\
         Authorization: Bearer {token}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
    );
    stream.write_all(text.as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let status = answer.split(' ').nth(1).unwrap().parse().unwrap();
    let body = answer.split_once("\r\n\r\n").unwrap().1.to_string();
    (status, body)
}

#[test]
fn an_order_sent_a_hundred_times_at_once_is_one() -> Res<()> {
    let market = market()?;
    let token = market.join(0)?;
    let (cart, total) = market.cart(&token, 120)?;
    let args = ["--port=0", "--commerce-port=0"].map(str::to_string);
    let Wish::Serve(config) = read(&args, |_| Ok(None))? else {
        return Err(Error::Bug("no config".to_string()));
    };
    let settings = serve::settings(&config.commerce.unwrap());
    let server = Server::bind(settings, Assets::none())?;
    let to = server.address();
    assert!(to.ip().is_loopback());
    let (stop, door) = (StopFlag::new(), Arc::clone(&market.door));
    let flag = stop.clone();
    let running = spawn_named("server", 1024 * 1024, move || {
        let answer = move |request: Request| door.answer(&request);
        server.run(Box::new(answer), &flag).unwrap();
    })?;
    let before = market
        .app
        .run(&Ctx::system(), |tx| tx.count(order::MODEL, Domain::All))?;
    let body = format!(r#"{{"cart":"{cart}","version":1,"total":"{total}"}}"#);
    let answers = Arc::new(Mutex::new(Vec::new()));
    let mut callers = Vec::new();
    for _ in 0..50 {
        let (code, token, body) = (market.codes[0].clone(), token.clone(), body.clone());
        let answers = Arc::clone(&answers);
        let call = move || {
            for _ in 0..2 {
                let answer = post(to, &code, &token, "orders/new", &body);
                lock(&answers).push(answer);
            }
        };
        callers.push(spawn_named("caller", 1024 * 1024, call)?);
    }
    for caller in callers {
        assert!(caller.join().is_ok());
    }
    stop.stop();
    assert!(running.join().is_ok());
    let answers = lock(&answers);
    assert_eq!(answers.len(), 100);
    assert!(
        answers.iter().all(|it| it.0 == 200 && *it == answers[0]),
        "{:?}",
        answers[0]
    );
    let after = market
        .app
        .run(&Ctx::system(), |tx| tx.count(order::MODEL, Domain::All))?;
    assert_eq!(after, before + 1);
    let bolt = market.bolt;
    let lines = field("product_id").eq(bolt);
    let lines = market
        .app
        .run(&Ctx::system(), |tx| tx.count("sale.order.line", lines))?;
    assert_eq!(lines, 1);
    Ok(())
}

/// What this account can do in the kernel, past the functions for customers.
fn open_ways(app: &App, ctx: &Ctx) -> Res<(usize, usize, Vec<String>)> {
    let models: Vec<(String, Vec<String>)> = app.run(&Ctx::system(), |tx| {
        let actions = |model: &ModelDef| model.actions.iter().map(|it| it.name.clone()).collect();
        let models = tx.registry().models().iter();
        Ok(models.map(|it| (it.name.clone(), actions(it))).collect())
    })?;
    let (mut found, mut tries) = (Vec::new(), 0);
    for (model, actions) in &models {
        let first = app.run(&Ctx::system(), |tx| tx.find(model, Domain::All))?;
        for access in [Access::Read, Access::Create, Access::Update, Access::Delete] {
            tries = usize::saturating_add(tries, 1);
            if app.run(ctx, |tx| tx.may(model, access))? {
                found.push(format!("{model} {access:?}"));
            }
        }
        let mut must_fail = |what: &str, result: Res<()>| {
            tries = usize::saturating_add(tries, 1);
            if result.is_ok() {
                found.push(format!("{model} {what}"));
            }
        };
        let all = || Domain::All;
        must_fail(
            "search",
            app.run(ctx, |tx| tx.search(model, all()).map(|_| ())),
        );
        must_fail(
            "count",
            app.run(ctx, |tx| tx.count(model, all()).map(|_| ())),
        );
        must_fail(
            "create",
            app.run(ctx, |tx| tx.create(model, vals! {}).map(|_| ())),
        );
        let Some(id) = first else { continue };
        let archive = || vals! { "active" => false };
        must_fail("label", app.run(ctx, |tx| tx.label(model, id).map(|_| ())));
        must_fail(
            "value",
            app.run(ctx, |tx| tx.get(model, id, "create_date").map(|_| ())),
        );
        must_fail(
            "write",
            app.run(ctx, |tx| tx.write(model, &[id], archive())),
        );
        must_fail("delete", app.run(ctx, |tx| tx.delete(model, &[id])));
        must_fail(
            "history",
            app.run(ctx, |tx| tx.history(model, id).map(|_| ())),
        );
        must_fail(
            "messages",
            app.run(ctx, |tx| tx.messages(model, id, 9).map(|_| ())),
        );
        must_fail(
            "followers",
            app.run(ctx, |tx| tx.followers(model, id).map(|_| ())),
        );
        must_fail(
            "note",
            app.run(ctx, |tx| tx.post(model, id, "x").map(|_| ())),
        );
        for action in actions {
            let press = |tx: &mut Tx| tx.run_action(model, action, &[id], &vals! {}).map(|_| ());
            must_fail(action, app.run(ctx, press));
        }
    }
    Ok((models.len(), tries, found))
}

#[test]
fn no_model_is_open_to_a_customer() -> Res<()> {
    let market = market()?;
    market.join(0)?;
    let (id, channel) = (market.members[0], market.channels[0]);
    let (ctx, _) = market
        .app
        .run(&Ctx::system(), |tx| member::entrance(tx, id, channel))?
        .unwrap();
    let (models, tries, found) = open_ways(&market.app, &ctx)?;
    assert!(found.is_empty(), "{found:?}");
    assert!(models > 90 && tries > 900, "{models} {tries}");
    // Even if somebody gives the account all that there is.
    market.app.run(&Ctx::system(), |tx| {
        let account = tx.link(member::MODEL, id, "user_id")?.unwrap();
        let groups = tx.search("res.groups", Domain::All)?;
        tx.set("res.users", account, "group_ids", groups)
    })?;
    let (_, _, found) = open_ways(&market.app, &ctx)?;
    assert!(found.is_empty(), "{found:?}");
    // The same questions of somebody of ours find a lot, so they do ask.
    let seller = user(&market.app, "another-seller", &[app_crm::ALL])?;
    let (_, _, found) = open_ways(&market.app, &Ctx::user(seller))?;
    assert!(found.len() > 200, "{}", found.len());
    println!(
        "{models} models, {tries} tries, {} open to a seller",
        found.len()
    );
    Ok(())
}

/// Two who may say yes press at once, each often, while the one who has asked tries to order it alone.
#[test]
fn a_yes_from_all_sides_at_once_makes_one_order() -> Res<()> {
    let market = market()?;
    let [buyer, other] = market.members;
    let seat = market.channels[0];
    let third = market.app.run(&Ctx::system(), |tx| {
        tx.set(member::MODEL, buyer, member::ALONE, member::NEVER)?;
        let company = tx.link(member::MODEL, buyer, "partner_id.commercial_id")?;
        let mut all = Vec::new();
        for name in ["one", "two"] {
            let vals = vals! { "name" => name, "type" => "contact", "parent_id" => company };
            let person = tx.create(partner::MODEL, vals)?;
            let vals = vals! {
                "partner_id" => person, "channel_ids" => vec![seat], "role" => member::APPROVER,
                "email" => format!("{name}@example.com"),
            };
            all.push(tx.create(member::MODEL, vals)?);
        }
        Ok(all)
    })?;
    let token = market.join(0)?;
    let mut market = market;
    let mut tokens = Vec::new();
    for id in third {
        market.members = [id, other];
        tokens.push(market.join(0)?);
    }
    let (cart, total) = market.cart(&token, 12)?;
    let body = format!(r#"{{"cart":"{cart}","version":1,"total":"{total}"}}"#);
    assert_eq!(market.call(&token, "orders/new", &body).0, 409);
    assert_eq!(market.call(&token, "approvals/ask", &body).0, 200);
    let count = |market: &Market| {
        market.app.run(&Ctx::system(), |tx| {
            tx.count(order::MODEL, field(app_commerce::order::MEMBER).eq(buyer))
        })
    };
    assert_eq!(count(&market)?, 0);
    let market = Arc::new(market);
    let marks = Arc::new(Mutex::new(Vec::new()));
    let mut running = Vec::new();
    for no in 0..8 {
        let (market, marks, body) = (Arc::clone(&market), Arc::clone(&marks), body.clone());
        let (path, token) = if no % 4 == 3 {
            ("orders/new", token.clone())
        } else {
            ("approvals/accept", tokens[no % 2].clone())
        };
        running.push(spawn_named("customer", 4 * 1024 * 1024, move || {
            for _ in 0..10 {
                let (status, told) = market.call(&token, path, &body);
                // Before the yes the one who has asked only hears that it waits.
                assert!(status == 200 || (path == "orders/new" && status == 409));
                if let Some(mark) = told.path("/order/mark") {
                    lock(&marks).push(mark.to_string());
                }
            }
        })?);
    }
    for one in running {
        assert!(one.join().is_ok());
    }
    let mut marks = lock(&marks).clone();
    assert!(marks.len() >= 60);
    marks.dedup();
    assert_eq!((marks.len(), count(&market)?), (1, 1));
    Ok(())
}

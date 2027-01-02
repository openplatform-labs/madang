//! The people of two customers at the port of their own, in the invented company with everything that it has.

use app_base::{partner, product};
use app_commerce::{member, site};
use app_sale::order;
use mbase::platform::{lock, spawn_named};
use mbase::{Clock, DateTime, Error, Json, Res};
use mhttp::{Assets, Method, Request, Server, StopFlag};
use mkernel::*;
use mprogram::commerce::Customers;
use mprogram::config::{Wish, read};
use mprogram::{serve, standard};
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
    bolt: i64,
}

fn market() -> Res<Market> {
    let app = open(standard::MODULES)?;
    app.run(&Ctx::system(), standard::load_demo)?;
    let (members, bolt) = app.run(&Ctx::system(), |tx| {
        let site = tx.create(site::MODEL, vals! { "name" => "매장" })?;
        let catalog = vals! { "name" => "모두", "site_id" => site };
        let catalog = tx.create(site::CATALOG, catalog)?;
        let vals = vals! { "name" => "볼트", "list_price" => 1000 };
        let bolt = tx.create(product::MODEL, vals)?;
        let template = tx.link(product::MODEL, bolt, "template_id")?.unwrap();
        tx.set(product::TEMPLATE, template, site::CATALOGS, vec![catalog])?;
        let mut members = [0; 2];
        for (place, name) in members.iter_mut().zip(["gap", "eul"]) {
            let vals = vals! { "name" => name, "type" => "company" };
            let company = tx.create(partner::MODEL, vals)?;
            let vals = vals! { "name" => name, "type" => "contact", "parent_id" => company };
            let person = tx.create(partner::MODEL, vals)?;
            let vals = vals! {
                "partner_id" => person, "site_id" => site, "email" => format!("{name}@example.com"),
            };
            *place = tx.create(member::MODEL, vals)?;
        }
        Ok((members, bolt))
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
        bolt,
    })
}

impl Market {
    fn call(&self, token: &str, path: &str, body: &str) -> (u16, Json) {
        let mut request = Request::new(Method::Post, &format!("/commerce/{path}"), body);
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

fn post(to: SocketAddr, token: &str, path: &str, body: &str) -> (u16, String) {
    let mut stream = TcpStream::connect(to).unwrap();
    let length = body.len();
    let text = format!(
        "POST /commerce/{path} HTTP/1.1\r\nHost: localhost\r\nX-Madang: 1\r\nContent-Type: application/json\r\n\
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
        let (token, body, answers) = (token.clone(), body.clone(), Arc::clone(&answers));
        let call = move || {
            for _ in 0..2 {
                let answer = post(to, &token, "orders/new", &body);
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
    let id = market.members[0];
    let (ctx, _) = market
        .app
        .run(&Ctx::system(), |tx| member::entrance(tx, id))?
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

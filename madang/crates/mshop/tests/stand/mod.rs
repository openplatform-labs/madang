//! A Madang with one good, one cart and one order.

use mbase::platform::{lock, spawn_named};
use mbase::{Json, Res};
use mhttp::{Assets, Method, Request, Response, Server, StopFlag};
use mshop::Site;
use mshop::config::{Wish, read};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

#[derive(Default)]
struct Heard {
    calls: Vec<(String, Json)>,
    is_ordered: bool,
    /// The cart waits for a yes.
    is_asked: bool,
    busy: usize,
}

pub struct Stand {
    pub site: Site,
    heard: Arc<Mutex<Heard>>,
    stop: StopFlag,
    running: Option<JoinHandle<()>>,
}

pub struct Told {
    pub body: String,
    pub cookie: String,
}

impl Told {
    pub fn has(&self, words: &str) -> bool {
        self.body.contains(words)
    }
}

pub fn act(name: &str, context: &str) -> String {
    format!(r#"{{"messages":[{{"action":{{"name":"{name}","context":{context}}}}}]}}"#)
}

pub fn arrive(location: &str) -> String {
    act("nav.open", &format!(r#"{{"location":"{location}"}}"#))
}

const ORDER: &str = r#"{"mark":"o1","name":"S1","date":"2027-01-02","state":"접수","reference":"","total":"105600","currency":"KRW"}"#;

fn respond(heard: &Mutex<Heard>, request: &Request) -> (u16, String) {
    let mut heard = lock(heard);
    let path = request.path.strip_prefix("/commerce/").unwrap().to_string();
    let body = request.json().unwrap();
    heard.calls.push((path.clone(), body.clone()));
    if heard.busy > 0 {
        heard.busy = heard.busy.saturating_sub(1);
        return (503, "{}".to_string());
    }
    assert_eq!(request.header("x-madang-site"), Some("0a1b"));
    let said = |name: &str| body.str(name).unwrap_or_default().to_string();
    let refuse = |status: u16, text: &str| (status, format!(r#"{{"error":"{text}"}}"#));
    match path.as_str() {
        "login" if said("password") == "yes" => {
            return (200, r#"{"token":"tok_buyer"}"#.to_string());
        }
        "login" => return refuse(401, "이메일이나 비밀번호가 맞지 않습니다."),
        "join" => return refuse(401, "초대가 끝났습니다."),
        _ => {}
    }
    let buys = match request.bearer() {
        Some("tok_buyer") => true,
        Some("viewer") => false,
        _ => return refuse(401, "로그인이 필요합니다."),
    };
    let mark = |line: &Json| line.str("mark").unwrap_or_default().to_string();
    let lines = body.arr("lines").unwrap_or_default();
    let is_unknown = lines.iter().any(|line| mark(line) != "p1");
    match path.as_str() {
        "me" => (
            200,
            format!(r#"{{"name":"김구매","company":"갑","seller":"우리","buys":{buys},"sees_prices":{buys},"signs":{buys}}}"#),
        ),
        "products" => (
            200,
            r#"{"rows":[{"mark":"p1","name":"볼트","code":"B-8","unit":"개","text":""}],"more":false}"#.to_string(),
        ),
        "addresses" => (200, r#"{"rows":[{"mark":"a1","name":"갑","address":""}],"more":false}"#.to_string()),
        "prices" | "cart" if is_unknown => refuse(404, "찾을 수 없습니다."),
        "prices" => (200, r#"{"currency":"KRW","rows":[{"mark":"p1","price":"800","stock":"있음"}]}"#.to_string()),
        "cart" if said("cart") == "c9" => refuse(404, "찾을 수 없습니다."),
        "cart" if heard.is_ordered && said("cart") == "c1" => refuse(409, "이미 주문한 장바구니입니다."),
        "cart" if heard.is_asked => refuse(409, "승인을 기다리는 장바구니입니다."),
        "cart" => (200, r#"{"cart":"c1","version":1,"lines":[]}"#.to_string()),
        "cart/one" if !heard.is_ordered => {
            let waits = heard.is_asked;
            let line = r#"{"mark":"p1","name":"볼트","unit":"개","quantity":"120"}"#;
            (200, format!(r#"{{"cart":"c1","waits":{waits},"lines":[{line}]}}"#))
        }
        "cart/one" => (
            200,
            format!(r#"{{"cart":"c1","version":1,"lines":[{{"mark":"p1","quantity":"120.000"}}],"order":{ORDER}}}"#),
        ),
        "cart/total" => (
            200,
            r#"{"untaxed":"96000","tax":"9600","total":"105600","currency":"KRW","version":1}"#.to_string(),
        ),
        "orders/new" if said("total") == "105600" => {
            heard.is_ordered = true;
            (200, format!(r#"{{"order":{ORDER}}}"#))
        }
        "orders/new" => (200, r#"{"changed":"105600"}"#.to_string()),
        "orders/again" => (
            200,
            r#"{"lines":[{"mark":"p1","name":"볼트","unit":"개","quantity":"30"}],"gone":["너트"]}"#.to_string(),
        ),
        "approvals/ask" => {
            heard.is_asked = true;
            (200, r#"{"asked":true}"#.to_string())
        }
        "approvals/withdraw" => {
            heard.is_asked = false;
            (200, r#"{"cart":"c1"}"#.to_string())
        }
        "approvals/one" => (
            200,
            r#"{"request":{"cart":"c1","state":"승인을 기다림"},"lines":[]}"#.to_string(),
        ),
        "approvals/accept" if said("total") == "105600" => (200, format!(r#"{{"order":{ORDER}}}"#)),
        "approvals/accept" => (200, r#"{"changed":"105600"}"#.to_string()),
        "orders/one" => (200, format!(r#"{{"order":{ORDER},"address":"","lines":[]}}"#)),
        "shipments/receive" | "evidence/one" | "evidence/sign" => (
            200,
            r#"{"evidence":{"mark":"e1","may_sign":true},"order":"o1","text":"{}","hash":"00","keys":[]}"#.to_string(),
        ),
        "evidence" => (200, r#"{"rows":[{"mark":"e1","kind":"주문"}]}"#.to_string()),
        "evidence/file" if said("order") == "o1" => (
            200,
            r#"{"name":"S-1\"\r\nX: 1","file":{"format":"madang-evidence-file/1"}}"#.to_string(),
        ),
        "evidence/file" => refuse(404, "찾을 수 없습니다."),
        "keys/new" if said("password") != "yes" => refuse(422, "지금 비밀번호가 맞지 않습니다."),
        "keys" | "keys/new" | "keys/end" => (200, r#"{"on":true,"rows":[{"mark":"k1"}]}"#.to_string()),
        _ => (200, "{}".to_string()),
    }
}

impl Stand {
    pub fn new(face: Option<&str>) -> Res<Stand> {
        let face = face.map(|face| format!(" --face {face}"));
        Stand::with(&format!("--port 0{}", face.unwrap_or_default()))
    }

    pub fn with(options: &str) -> Res<Stand> {
        let heard = Arc::new(Mutex::new(Heard::default()));
        let settings = mhttp::Config::new(SocketAddr::from(([127, 0, 0, 1], 0)));
        let server = Server::bind(settings, Assets::none())?;
        let port = server.address().port();
        let stop = StopFlag::new();
        let (own, flag) = (Arc::clone(&heard), stop.clone());
        let running = spawn_named("madang", 1024 * 1024, move || {
            let answer = move |request: Request| {
                let (status, body) = respond(&own, &request);
                Response::json(status, body)
            };
            server.run(Box::new(answer), &flag).unwrap();
        })?;
        let options = format!("--web ../../shop --code 0a1b --madang-port {port} {options}");
        let options: Vec<String> = options.split(' ').map(str::to_string).collect();
        let Wish::Serve(config) = read(&options)? else {
            return Err(mbase::Error::Bug("no config".to_string()));
        };
        mshop::assets(&config)?;
        Ok(Stand {
            site: Site::new(&config)?,
            heard,
            stop,
            running: Some(running),
        })
    }

    pub fn ask(&self, cookie: &str, body: &str) -> Told {
        let mut request = Request::new(Method::Post, "/a2ui", body);
        if !cookie.is_empty() {
            request.headers.add("Cookie", cookie);
        }
        let response = self.site.answer(&request);
        assert_eq!(response.status(), 200);
        Told {
            body: String::from_utf8_lossy(response.body()).to_string(),
            cookie: response
                .header_value("Set-Cookie")
                .unwrap_or_default()
                .to_string(),
        }
    }

    pub fn login(&self) -> Told {
        self.ask("", &act("auth.login", r#"{"email":"a","password":"yes"}"#))
    }

    pub fn calls(&self) -> Vec<String> {
        lock(&self.heard)
            .calls
            .iter()
            .map(|it| it.0.clone())
            .collect()
    }

    /// What came with the last call of this path.
    pub fn said(&self, path: &str, name: &str) -> String {
        let heard = lock(&self.heard);
        let call = heard.calls.iter().rev().find(|it| it.0 == path);
        call.map(|it| it.1.str(name).unwrap_or_default().to_string())
            .unwrap_or_default()
    }

    pub fn be_busy(&self, times: usize) {
        lock(&self.heard).busy = times;
    }

    pub fn stop(&mut self) {
        self.stop.stop();
        if let Some(running) = self.running.take() {
            assert!(running.join().is_ok());
        }
    }
}

impl Drop for Stand {
    fn drop(&mut self) {
        self.stop();
    }
}

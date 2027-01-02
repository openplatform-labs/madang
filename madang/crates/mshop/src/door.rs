//! Who a browser is. It has a cookie, and only here does that become the token which Madang knows.

use crate::memory::Memory;
use crate::upstream::{Told, Upstream};
use mbase::crypto::{sha256, to_hex};
use mbase::platform::log;
use mbase::{Json, Res};
use mhttp::Request;
use std::net::IpAddr;

const DAY_SECS: i64 = 86_400;

/// Everything that goes through, and for how long an answer stays true.
const OPEN: [(&str, i64); 36] = [
    ("me", 60_000),
    ("products", 60_000),
    ("prices", 60_000),
    ("addresses", 0),
    ("cart", 0),
    ("cart/one", 0),
    ("cart/total", 0),
    ("orders/new", 0),
    ("orders", 0),
    ("orders/one", 0),
    ("orders/again", 0),
    ("approvals", 0),
    ("approvals/one", 0),
    ("approvals/ask", 0),
    ("approvals/accept", 0),
    ("approvals/return", 0),
    ("approvals/withdraw", 0),
    ("quotes", 0),
    ("quotes/one", 0),
    ("quotes/ask", 0),
    ("quotes/accept", 0),
    ("quotes/say", 0),
    ("quotes/decline", 0),
    ("people", 0),
    ("people/save", 0),
    ("people/invite", 0),
    ("people/rule", 0),
    ("shipments", 0),
    ("invoices", 0),
    ("shipments/receive", 0),
    ("evidence", 0),
    ("evidence/one", 0),
    ("evidence/sign", 0),
    ("evidence/file", 0),
    ("keys", 0),
    ("keys/end", 0),
];

pub struct Door {
    pub madang: Upstream,
    pub memory: Memory,
    /// Behind a proxy with HTTPS.
    pub is_https: bool,
    /// Then the proxy says where somebody comes from.
    pub is_behind_proxy: bool,
}

/// Somebody who has just come in.
pub struct Entered {
    pub token: String,
    pub cookie: String,
}

impl Door {
    /// Asks Madang as the one who has this token, or remembers what it has said to them.
    pub fn ask(&self, token: &str, path: &str, body: &Json) -> Res<Told> {
        let Some((path, age)) = OPEN.iter().find(|(open, _)| *open == path) else {
            return Ok(told(404, "찾을 수 없습니다."));
        };
        if token.is_empty() {
            return Ok(told(401, "로그인이 필요합니다."));
        }
        let body = body.to_string();
        let (session, question) = (session(token), format!("{path} {body}"));
        if *age > 0
            && let Some(body) = self.memory.find(&session, &question, *age)
        {
            return Ok(Told { status: 200, body });
        }
        let told = self.madang.ask(path, token, &body, true);
        match &told {
            Ok(told) if told.status == 200 && *age > 0 => {
                self.memory.keep(&session, &question, &told.body);
            }
            Ok(told) if told.status == 401 => self.memory.forget(&session),
            Ok(_) => {}
            Err(error) => {
                log("warn", &format!("{path}: {error}"));
                // The goods may be looked at while nobody answers, but no price.
                if matches!(*path, "products" | "me")
                    && let Some(body) = self.memory.old(&session, &question)
                {
                    return Ok(Told { status: 200, body });
                }
            }
        }
        told
    }

    /// Who they are may have changed by what they have just done: how much waits for them.
    pub fn look_again(&self, token: &str) {
        self.memory.forget_one(&session(token), "me {}");
    }

    /// The goods that they have seen before, for when nobody can look them up.
    pub fn seen(&self, token: &str, text: &str) -> Vec<Json> {
        self.memory.seen(&session(token), text)
    }

    /// `path` is `login` or `join`. The token goes into the cookie and nowhere else.
    pub fn enter(
        &self,
        request: &Request,
        path: &str,
        words: Vec<(&str, Json)>,
    ) -> Res<Result<Entered, Told>> {
        let body = self.with_address(request, words);
        // An invitation is used up by the first try, so a second one would hear that it is unknown.
        let told = self.madang.ask(path, "", &body, path == "login")?;
        if told.status != 200 {
            return Ok(Err(told));
        }
        let token = Json::parse(&told.body)?.str("token")?.to_string();
        let cookie = self.cookie(&token, DAY_SECS);
        Ok(Ok(Entered { token, cookie }))
    }

    /// `path` is `password` or `keys/new`. Both ask for the password that they have, so a guesser is counted.
    pub fn with_password(
        &self,
        request: &Request,
        token: &str,
        path: &str,
        words: Vec<(&str, Json)>,
    ) -> Res<Told> {
        if token.is_empty() {
            return Ok(told(401, "로그인이 필요합니다."));
        }
        let body = self.with_address(request, words);
        self.madang.ask(path, token, &body, false)
    }

    /// Gives the cookie that ends the one they have. If Madang doesn't answer, its session ends by itself later, and nobody
    /// has the token any more.
    pub fn leave(&self, token: &str) -> String {
        if !token.is_empty() {
            self.memory.forget(&session(token));
            if let Err(error) = self.madang.ask("logout", token, "{}", true) {
                log("warn", &format!("logout: {error}"));
            }
        }
        self.cookie("", 0)
    }

    fn with_address(&self, request: &Request, mut words: Vec<(&str, Json)>) -> String {
        let from = self.peer(request).to_string();
        words.push(("from", Json::from(from.as_str())));
        Json::obj(words).to_string()
    }

    /// Of the addresses in `X-Forwarded-For` only the last is from our own proxy. The others are what the browser says.
    fn peer(&self, request: &Request) -> IpAddr {
        if !self.is_behind_proxy {
            return request.peer;
        }
        let all = request.headers.all("x-forwarded-for").join(",");
        let last = all.rsplit(',').next().unwrap_or_default();
        last.trim().parse().unwrap_or(request.peer)
    }

    /// With `__Host-` no other site of the same domain can plant one.
    fn cookie_name(&self) -> &'static str {
        if self.is_https {
            "__Host-madang_shop"
        } else {
            "madang_shop"
        }
    }

    pub fn cookie(&self, token: &str, secs: i64) -> String {
        let secure = if self.is_https { "; Secure" } else { "" };
        format!(
            "{}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={secs}{secure}",
            self.cookie_name()
        )
    }

    /// Of a cookie only what can be a token, since it goes into a header.
    pub fn token(&self, request: &Request) -> String {
        let token = request.cookie(self.cookie_name()).unwrap_or_default();
        let is_plain = token
            .chars()
            .all(|it| it.is_ascii_alphanumeric() || matches!(it, '_' | '-' | '.'));
        if is_plain && token.len() <= 200 {
            token.to_string()
        } else {
            String::new()
        }
    }
}

fn session(token: &str) -> String {
    to_hex(&sha256(token.as_bytes()))
}

fn told(status: u16, text: &str) -> Told {
    let body = Json::obj(vec![("error", Json::from(text))]).to_string();
    Told { status, body }
}

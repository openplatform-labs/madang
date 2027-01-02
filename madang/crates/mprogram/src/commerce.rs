//! What the programs in front of the customers call, at a port of its own. They bring no right with them: who somebody is, only
//! their token says, and that comes from here after the right password. Each says whose site it is, and that only narrows: a
//! token is good in the channel where its owner has logged in, and nowhere else. `app_commerce::desk` answers the rest. Nobody of us
//! logs in here, and guessing here takes nothing from those who log in where we work.

use app_commerce::{desk, member, site};
use mbase::platform::log;
use mbase::{Clock, Error, Json, Res};
use mhttp::{LoginGuard, Method, Request, Response, Session, Sessions};
use mkernel::{Ctx, Tx};
use mui::password::{Gate, check_new, hash, matches};
use mui::{App, Rules};
use std::net::IpAddr;
use std::sync::Arc;

const WRONG: &str = "이메일이나 비밀번호가 맞지 않습니다.";
const EXPIRED: &str = "초대가 맞지 않거나 기한이 지났습니다. 담당자에게 다시 부탁하십시오.";
const CLOSED: &str = "이 사이트는 지금 열려 있지 않습니다. 담당자에게 문의하십시오.";
/// With the code of the site.
const SITE: &str = "x-madang-site";
const START: &str = "/commerce/";
/// How many passwords are checked at the same time. Those of our people have other places.
const MAX_HASHING: usize = 2;

pub struct Customers {
    app: App,
    /// Of members, not of users.
    sessions: Sessions,
    guard: LoginGuard,
    gate: Gate,
    rounds: u32,
}

impl Customers {
    pub fn new(app: App, clock: Clock, rules: Rules) -> Customers {
        let clock = Arc::new(clock);
        Customers {
            app,
            sessions: Sessions::new(Arc::clone(&clock), rules.sessions),
            guard: LoginGuard::new(clock),
            gate: Gate::new(MAX_HASHING),
            rounds: rules.hash_rounds,
        }
    }

    pub fn answer(&self, request: &Request) -> Response {
        let path = request.path.strip_prefix(START);
        let (Method::Post, Some(path)) = (request.method, path) else {
            return refuse(404, "찾을 수 없습니다.");
        };
        let body = match request.json() {
            Ok(body) => body,
            Err(error) => return failed(&error),
        };
        self.at(request, path, &body)
            .unwrap_or_else(|error| failed(&error))
    }

    fn at(&self, request: &Request, path: &str, body: &Json) -> Res<Response> {
        let code = request.header(SITE).unwrap_or_default();
        let Some(channel) = self.run(|tx| site::opens(tx, code))? else {
            log("warn", "commerce: a call from no site that is open");
            return Ok(refuse(401, CLOSED));
        };
        match path {
            "login" => self.login(channel, request, body),
            "join" => self.join(channel, body),
            _ => match self.who(channel, request)? {
                Some((session, ctx)) => self.inside(session, &ctx, path, request, body),
                None => Ok(refuse(401, "로그인이 필요합니다.")),
            },
        }
    }

    /// The session of the token, if it is of this channel and its member may still come in.
    fn who(&self, channel: i64, request: &Request) -> Res<Option<(Session, Ctx)>> {
        let session = request
            .bearer()
            .and_then(|token| self.sessions.of_token(token))
            .filter(|session| session.place == channel);
        let Some(session) = session else {
            return Ok(None);
        };
        let found = self.run(|tx| member::entrance(tx, session.user, channel))?;
        if found.is_none() {
            self.sessions.revoke(session.id);
        }
        Ok(found.map(|(ctx, _)| (session, ctx)))
    }

    fn inside(
        &self,
        session: Session,
        ctx: &Ctx,
        path: &str,
        request: &Request,
        body: &Json,
    ) -> Res<Response> {
        match path {
            "logout" => {
                self.sessions.revoke(session.id);
                Ok(Response::json(200, "{}".to_string()))
            }
            "password" => self.new_password(session, request, body),
            "keys/new" => self.new_key(session, ctx, request, body),
            _ => {
                let told = self
                    .app
                    .run(ctx, |tx| desk::answer(tx, session.place, path, body))?;
                Ok(Response::json(200, told.to_string()))
            }
        }
    }

    /// `{"email", "password", "from"}`. The last is the address of the browser, as the program in front sees it: all its
    /// calls come from the same one.
    fn login(&self, channel: i64, request: &Request, body: &Json) -> Res<Response> {
        let email = member::spelling(body.str("email").map_err(|_| unreadable("email"))?);
        let password = body.str("password").map_err(|_| unreadable("password"))?;
        let peer = peer(request, body)?;
        // First the gate, so a full one doesn't count as a wrong password.
        let Ok(_pass) = self.gate.enter() else {
            return Ok(busy());
        };
        if let Err(error) = self.guard.attempt(&email, peer) {
            return Ok(refuse(429, &error.user_message()));
        }
        let known = self.run(|tx| member::by_email(tx, channel, &email))?;
        let hash = known.as_ref().map(|(_, hash)| hash.as_str());
        let fits = matches(password, hash, self.rounds)?;
        let Some((id, hash)) = known.filter(|_| fits) else {
            return Ok(refuse(401, WRONG));
        };
        self.guard.succeeded(&email, peer);
        self.open(id, channel, &member::seal(&hash))
    }

    /// `{"code", "password"}`, of somebody who was invited.
    fn join(&self, channel: i64, body: &Json) -> Res<Response> {
        let code = body.str("code").map_err(|_| unreadable("code"))?;
        let password = body.str("password").map_err(|_| unreadable("password"))?;
        check_new(password)?;
        if self.run(|tx| member::invited(tx, channel, code))?.is_none() {
            return Ok(refuse(401, EXPIRED));
        }
        let Ok(_pass) = self.gate.enter() else {
            return Ok(busy());
        };
        let hash = hash(password, self.rounds)?;
        // Somebody else may have used it in the meantime.
        let joined = self.run(|tx| {
            let found = member::invited(tx, channel, code)?;
            if let Some(id) = found {
                member::set_password(tx, id, &hash)?;
            }
            Ok(found)
        })?;
        let Some(id) = joined else {
            return Ok(refuse(401, EXPIRED));
        };
        self.sessions.revoke_user(id, None);
        self.open(id, channel, &member::seal(&hash))
    }

    /// Whether this is the password of the one who is in already. Gives its hash, or what to answer.
    fn is_theirs(
        &self,
        session: Session,
        request: &Request,
        body: &Json,
        password: &str,
    ) -> Res<Result<String, Response>> {
        let peer = peer(request, body)?;
        // No email has a space in front.
        let account = format!(" member {}", session.user);
        if let Err(error) = self.guard.attempt(&account, peer) {
            return Ok(Err(refuse(429, &error.user_message())));
        }
        let member = session.user;
        let known = self.run(|tx| tx.text(member::MODEL, member, "password"))?;
        if !matches(password, Some(&known), self.rounds)? {
            return Ok(Err(refuse(422, "지금 비밀번호가 맞지 않습니다.")));
        }
        self.guard.succeeded(&account, peer);
        Ok(Ok(known))
    }

    /// `{"old", "new"}`. The other sessions of this person end.
    fn new_password(&self, session: Session, request: &Request, body: &Json) -> Res<Response> {
        let old = body.str("old").map_err(|_| unreadable("old"))?;
        let new = body.str("new").map_err(|_| unreadable("new"))?;
        check_new(new)?;
        let Ok(_pass) = self.gate.enter() else {
            return Ok(busy());
        };
        let known = match self.is_theirs(session, request, body, old)? {
            Ok(known) => known,
            Err(answer) => return Ok(answer),
        };
        let member = session.user;
        let hash = hash(new, self.rounds)?;
        let is_same = self.run(|tx| {
            // An invitation or another change came first.
            if tx.text(member::MODEL, member, "password")? != known {
                return Ok(false);
            }
            member::set_password(tx, member, &hash)?;
            Ok(true)
        })?;
        if !is_same {
            return Ok(refuse(409, "비밀번호가 그 사이에 바뀌었습니다."));
        }
        self.sessions.revoke_user(member, Some(session.id));
        Ok(Response::json(200, "{}".to_string()))
    }

    /// The password once more, and the key. Whoever finds an open screen can't sign for its owner with a device of their own.
    fn new_key(
        &self,
        session: Session,
        ctx: &Ctx,
        request: &Request,
        body: &Json,
    ) -> Res<Response> {
        let password = body.str("password").map_err(|_| unreadable("password"))?;
        let Ok(_pass) = self.gate.enter() else {
            return Ok(busy());
        };
        if let Err(answer) = self.is_theirs(session, request, body, password)? {
            return Ok(answer);
        }
        let told = self
            .app
            .run(ctx, |tx| desk::new_key(tx, session.place, body))?;
        Ok(Response::json(200, told.to_string()))
    }

    /// A new session, unless the password that it is for has changed by now: whoever changes it ends the sessions that are
    /// there, and this one could come right after.
    fn open(&self, member: i64, channel: i64, seal: &str) -> Res<Response> {
        let (session, token) = self.sessions.open(member, channel)?;
        let now = self.run(|tx| member::entrance(tx, member, channel))?;
        if now.is_none_or(|(_, now)| now != seal) {
            self.sessions.revoke(session.id);
            return Ok(refuse(401, WRONG));
        }
        let told = Json::obj(vec![("token", Json::from(token.as_str()))]);
        Ok(Response::json(200, told.to_string()))
    }

    fn run<T, F: FnOnce(&mut Tx) -> Res<T>>(&self, work: F) -> Res<T> {
        self.app.run(&Ctx::system(), work)
    }
}

fn peer(request: &Request, body: &Json) -> Res<IpAddr> {
    match body.get("from") {
        None | Some(Json::Null) => Ok(request.peer),
        Some(from) => from
            .as_str()
            .and_then(|from| from.parse().ok())
            .ok_or_else(|| unreadable("from")),
    }
}

fn unreadable(name: &str) -> Error {
    Error::Invalid(format!("요청의 '{name}'을(를) 읽을 수 없습니다."))
}

fn busy() -> Response {
    refuse(503, "지금 로그인이 많습니다. 잠시 뒤에 다시 하십시오.")
}

fn refuse(status: u16, text: &str) -> Response {
    let body = Json::obj(vec![("error", Json::from(text))]);
    Response::json(status, body.to_string())
}

/// What `desk` has written for the customer goes out. Of anything else only the log hears.
fn failed(error: &Error) -> Response {
    match error {
        Error::NotFound(text) => refuse(404, text),
        Error::Conflict(text) => refuse(409, text),
        Error::Invalid(text) => refuse(422, text),
        Error::Overflow => refuse(422, "수가 너무 큽니다."),
        Error::Access(text) => refuse(403, text),
        Error::Storage(_) | Error::Bug(_) => {
            log("error", &format!("commerce: {error}"));
            refuse(503, "지금은 처리하지 못했습니다. 잠시 뒤에 다시 하십시오.")
        }
    }
}

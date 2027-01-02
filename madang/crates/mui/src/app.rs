//! The door to the browser: sessions, repeated requests, and one transaction for each request.

mod outside;
mod seal;

use crate::a2ui::{Message, Tone, Wire};
use crate::act::{Act, Target, What};
use crate::ask::Ask;
use crate::desk::{Desk, Desks};
use crate::incoming::{About, Call, Incoming, Part};
use crate::password::{Gate, ROUNDS, Secrets, check_new, hash};
use crate::place::Place;
use crate::reply::Reply;
use crate::views::{Screens, Views};
use crate::{dispatch, form, screen, shell, todo};
use mbase::platform::{lock, log};
use mbase::{Clock, Error, Json, Res};
use mhttp::{LoginGuard, Request, Response, Session, SessionRules, Sessions};
use mkernel::{Builder, Channel, Ctx, Db, Registry, Twin, Tx};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// What a crate with models and screens offers. The program lists its modules in the order in which they build on each
/// other.
#[derive(Debug, Clone, Copy)]
pub struct Module {
    pub models: fn(&mut Builder) -> Res<()>,
    /// Those of the daily work.
    pub screens: fn(&mut Screens),
    /// Those of the administration. The two channels share nothing, so what both show is declared in both.
    pub admin: fn(&mut Screens),
}

/// For a module without screens in one of the channels.
pub fn no_screens(_: &mut Screens) {}

/// The screens of the program at each of its channels.
#[derive(Debug, Default)]
pub struct Channels {
    pub office: Views,
    pub admin: Views,
}

/// The declarations of all modules, checked. The error of either step lists all its problems.
pub fn declare(modules: &[Module]) -> Res<(Registry, Channels)> {
    let registry = declare_models(modules, |_: &mut Builder| Ok(()))?;
    let views = declare_screens(modules, &registry, |_: &mut Screens| {})?;
    Ok((registry, views))
}

/// The first half of `declare`. `more` adds what no `Module` has, since it was read from files.
pub fn declare_models<F: FnOnce(&mut Builder) -> Res<()>>(
    modules: &[Module],
    more: F,
) -> Res<Registry> {
    let mut models = Builder::new();
    form::saved::register(&mut models)?;
    todo::register(&mut models)?;
    for module in modules {
        (module.models)(&mut models)?;
    }
    more(&mut models)?;
    models.build()
}

/// The second half. `more` adds screens to the office.
pub fn declare_screens<F: FnOnce(&mut Screens)>(
    modules: &[Module],
    registry: &Registry,
    more: F,
) -> Res<Channels> {
    let (mut office, mut admin) = (Screens::new(), Screens::new());
    todo::screens(&mut office);
    for module in modules {
        (module.screens)(&mut office);
        (module.admin)(&mut admin);
    }
    more(&mut office);
    Ok(Channels {
        office: office.build(registry)?,
        admin: admin.build(registry)?,
    })
}

#[derive(Debug, Clone, Copy)]
pub struct Rules {
    pub sessions: SessionRules,
    /// Those of the administration.
    pub admin_sessions: SessionRules,
    /// See `password::ROUNDS`.
    pub hash_rounds: u32,
    /// How many passwords may be checked at the same time.
    pub max_hashing: usize,
}

impl Default for Rules {
    fn default() -> Rules {
        Rules {
            sessions: SessionRules::default(),
            // Shorter, since more can be done with one that was left open.
            admin_sessions: SessionRules {
                cookie: "madang_admin_session",
                idle_secs: 30 * 60,
                total_secs: 8 * 3600,
                ..SessionRules::default()
            },
            hash_rounds: ROUNDS,
            max_hashing: 4,
        }
    }
}

/// Answers `POST /a2ui`. The server has checked the method, the path, the origin and `X-Madang` before. This is one channel
/// of the program: people log in to each on their own, and what they may do there is decided by `Channel`.
pub struct App {
    shared: Arc<Shared>,
    channel: Channel,
    channels: Arc<Channels>,
    sessions: Sessions,
    desks: Desks,
}

/// What the channels have in common. Whoever guesses passwords at both is slowed down as if it were one.
struct Shared {
    db: Mutex<Db>,
    clock: Arc<Clock>,
    guard: LoginGuard,
    gate: Gate,
    rules: Rules,
}

impl App {
    /// The channel of the daily work. `clock` is for the sessions. `db` has one of its own.
    pub fn new(db: Db, channels: Channels, clock: Clock, rules: Rules) -> App {
        let clock = Arc::new(clock);
        App {
            sessions: Sessions::new(Arc::clone(&clock), rules.sessions),
            shared: Arc::new(Shared {
                db: Mutex::new(db),
                guard: LoginGuard::new(Arc::clone(&clock)),
                clock,
                gate: Gate::new(rules.max_hashing),
                rules,
            }),
            channel: Channel::Office,
            channels: Arc::new(channels),
            desks: Desks::default(),
        }
    }

    /// The administration of the same data. Call it once: each has sessions of its own.
    pub fn admin(&self) -> App {
        let shared = Arc::clone(&self.shared);
        App {
            sessions: Sessions::new(Arc::clone(&shared.clock), shared.rules.admin_sessions),
            shared,
            channel: Channel::Admin,
            channels: Arc::clone(&self.channels),
            desks: Desks::default(),
        }
    }

    /// Which of the two this is.
    pub fn channel(&self) -> Channel {
        self.channel
    }

    /// Slows down whoever guesses. For what the program lets in by other means than a password.
    pub fn guard(&self) -> &LoginGuard {
        &self.shared.guard
    }

    fn views(&self) -> &Views {
        match self.channel {
            Channel::Admin => &self.channels.admin,
            // Nobody opens a screen as a customer: `Tx` refuses them here.
            Channel::Office | Channel::Customer => &self.channels.office,
        }
    }

    pub fn respond(&self, request: &Request) -> Response {
        let read = request.json().and_then(|body| Incoming::read(&body));
        let result = match read {
            Ok(incoming) => match self.sessions.find(request) {
                Some(session) => self.inside(request, session, &incoming),
                None => self.outside(request, &incoming),
            },
            Err(error) => {
                log("warn", &format!("bad request: {error}"));
                return Response::json(400, "{}".to_string());
            }
        };
        result.unwrap_or_else(|error| {
            log("error", &error.to_string());
            let status = if let Error::Storage(_) = error {
                503
            } else {
                500
            };
            Response::json(status, "{}".to_string())
        })
    }

    /// Work on the database that isn't a request, such as seeding and reading a setting.
    pub fn run<T, F: FnOnce(&mut Tx) -> Res<T>>(&self, ctx: &Ctx, work: F) -> Res<T> {
        lock(&self.shared.db).run(ctx, work)
    }

    /// Whether the program has to open the records again before anything works. See `Db::is_lost`.
    pub fn is_lost(&self) -> bool {
        lock(&self.shared.db).is_lost()
    }

    /// Writes all data into one file, and gives back when it is complete. The files can be copied then.
    pub fn checkpoint(&self) -> Res<()> {
        lock(&self.shared.db).checkpoint()
    }

    /// All data as it is now, for a try in another folder. See `Db::twin`.
    pub fn twin(&self, dir: &Path) -> Res<Twin> {
        lock(&self.shared.db).twin(dir)
    }

    /// The text for `res.users.password`. It takes a moment, so don't call it within `run`.
    pub fn hash(&self, password: &str) -> Res<String> {
        check_new(password)?;
        hash(password, self.shared.rules.hash_rounds)
    }

    /// A session without a password: the value for the `Cookie` header. For tests.
    pub fn open_session(&self, user: i64) -> Res<String> {
        let request = Request::new(mhttp::Method::Post, "/a2ui", "");
        let (session, cookie) = self.sessions.create(&request, user)?;
        if let Some(seal) = seal::current(&mut lock(&self.shared.db), self.channel, user)? {
            self.desks.of(session.id).seal(&seal);
        }
        Ok(cookie.split(';').next().unwrap_or("").to_string())
    }

    fn inside(&self, request: &Request, session: Session, incoming: &Incoming) -> Res<Response> {
        for part in &incoming.parts {
            match part {
                Part::Act(act) if matches!(act.what, What::Login(_) | What::Logout) => {
                    return self.change_user(request, session, incoming, act);
                }
                _ => {}
            }
        }
        let desk = self.desks.of(session.id);
        // An answer that got lost. A second look at the passwords could fail, since the first request has changed them.
        if let Some(body) = desk.answer(&incoming.rid) {
            return Ok(Response::json(200, body));
        }
        let secrets = self.secrets(request, session.user, desk, incoming);
        // From here to the end nobody else changes anything, so a request that was sent twice acts once.
        let mut db = lock(&self.shared.db);
        if let Some(body) = desk.answer(&incoming.rid) {
            return Ok(Response::json(200, body));
        }
        let seal = seal::current(&mut db, self.channel, session.user)?;
        if !seal.is_some_and(|seal| desk.has_seal(&seal)) {
            drop(db);
            self.sessions.revoke(session.id);
            return self.outside(request, incoming);
        }
        let secrets = match secrets {
            Ok(secrets) => secrets,
            Err(Error::Storage(text)) => return Err(Error::Storage(text)),
            Err(error) => {
                shell::errors::note(&error);
                let mut reply = Reply::new();
                shell::errors::in_dialog(&mut reply, &error);
                return respond_with(200, reply.into_messages(&incoming.rid));
            }
        };
        let body = self.answer(&mut db, session, incoming, &secrets)?;
        if !secrets.is_empty()
            && let Some(seal) = seal::current(&mut db, self.channel, session.user)?
        {
            // Whoever changes the own password stays, and the other sessions of the user end.
            desk.seal(&seal);
        }
        let writes = |part: &Part| matches!(part, Part::Act(act) if act.what.writes());
        if incoming.parts.iter().any(writes) {
            desk.keep_answer(&incoming.rid, &body);
        }
        Ok(Response::json(200, body))
    }

    fn answer(
        &self,
        db: &mut Db,
        session: Session,
        incoming: &Incoming,
        secrets: &Secrets,
    ) -> Res<String> {
        let mut messages = Vec::new();
        for (index, part) in incoming.parts.iter().enumerate() {
            let ask = Ask {
                views: self.views(),
                rid: &incoming.rid,
                here: match part {
                    Part::Act(act) => act.here.clone(),
                    _ => Place::Home,
                },
                main: &incoming.main,
                dialog: &incoming.dialog,
                desk: self.desks.of(session.id),
                secrets,
            };
            let ctx = Ctx::at(self.channel, session.user);
            let reply = match part {
                Part::Act(act) => run_act(db, &ctx, &ask, act),
                Part::Call(call) => run_call(db, &ctx, &ask, call),
                Part::Complaint(text) => {
                    log("warn", &format!("the browser refused a message: {text}"));
                    Ok(Reply::new())
                }
            };
            let reply = match reply {
                // The parts before it have been done, so the browser must not send all of them again.
                Err(error) if index > 0 => {
                    shell::errors::note(&error);
                    let mut reply = Reply::new();
                    reply.notice(Tone::Bad, &error.user_message());
                    reply
                }
                reply => reply?,
            };
            messages.extend(reply.into_messages(&incoming.rid));
        }
        Ok(body_of(&messages))
    }

    /// Checks and hashes the passwords of a dialog.
    fn secrets(
        &self,
        request: &Request,
        user: i64,
        desk: Desk<'_>,
        incoming: &Incoming,
    ) -> Res<Secrets> {
        for part in &incoming.parts {
            if let Part::Act(act) = part
                && let What::Submit { dialog, .. } = &act.what
            {
                let open = desk.dialog(dialog)?;
                let view = self.views().dialog(&open.name)?;
                return self.dialog_secrets(request, user, view, &incoming.dialog);
            }
        }
        Ok(Secrets::default())
    }
}

/// The reply of an error is an answer like any other. Only a broken storage is told to the browser as a failure, since
/// the same request may work later, and a start without a frame, since there is nothing yet that could show a message.
fn run_act(db: &mut Db, ctx: &Ctx, ask: &Ask, act: &Act) -> Res<Reply> {
    let result = db.run(ctx, |tx| {
        let mut reply = Reply::new();
        dispatch::act(ask, tx, &mut reply, &act.what)?;
        Ok(reply)
    });
    let error = match result {
        Ok(reply) => return Ok(reply),
        Err(Error::Storage(text)) => return Err(Error::Storage(text)),
        Err(error) if act.what == What::Start => return Err(error),
        Err(error) => error,
    };
    shell::errors::note(&error);
    let mut reply = Reply::new();
    if shows_old_state(act) {
        reply = db.run(ctx, |tx| fresh(ask, tx)).unwrap_or_default();
    }
    shell::errors::explain(ask, &mut reply, &act.what, &error);
    Ok(reply)
}

/// The screen has moved the card or the bar already, and a queue may offer what somebody else has done.
fn shows_old_state(act: &Act) -> bool {
    match &act.what {
        What::Move(_) | What::MoveDays(_) => true,
        What::Run(run) => matches!(run.on, Target::Queue { .. }),
        _ => false,
    }
}

fn fresh(ask: &Ask, tx: &mut Tx) -> Res<Reply> {
    let mut reply = Reply::new();
    screen::refresh(ask, tx, &mut reply)?;
    shell::renew(ask, tx, &mut reply)?;
    Ok(reply)
}

fn run_call(db: &mut Db, ctx: &Ctx, ask: &Ask, call: &Call) -> Res<Reply> {
    let mut reply = Reply::new();
    let result = match &call.about {
        About::Commands => db
            .run(ctx, |tx| {
                shell::command::search(ask, tx, &call.query, call.limit)
            })
            .map(|hits| hits.json()),
        About::Records { source, row } => db
            .run(ctx, |tx| {
                form::search::records(ask, tx, source, row, &call.query, call.limit)
            })
            .map(|hits| hits.json()),
    };
    match result {
        Ok(hits) => reply.answer(&call.id, &hits),
        Err(Error::Storage(text)) => return Err(Error::Storage(text)),
        Err(error) => {
            shell::errors::note(&error);
            reply.refuse(&call.id, "refused", &error.user_message());
        }
    }
    Ok(reply)
}

fn body_of(messages: &[Message]) -> String {
    let messages = messages.iter().map(|message| message.json()).collect();
    Json::obj(vec![("messages", Json::Arr(messages))]).to_string()
}

fn respond_with(status: u16, messages: Vec<Message>) -> Res<Response> {
    Ok(Response::json(status, body_of(&messages)))
}

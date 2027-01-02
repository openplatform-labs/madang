//! Requests of people who aren't logged in, and how they get in.

use super::seal::seal;
use super::{App, body_of, respond_with};
use crate::a2ui::Message;
use crate::act::{Act, Login, What};
use crate::ask::Ask;
use crate::incoming::{Incoming, Part};
use crate::password::{Secrets, check_new, hash, matches};
use crate::place::Place;
use crate::reply::Reply;
use crate::shell::{COMPANY, login};
use crate::views::{DialogView, ParamKind};
use mbase::platform::lock;
use mbase::{Error, Json, Res};
use mhttp::{Request, Response, Session};
use mkernel::{Channel, Ctx, field};

impl App {
    pub(super) fn outside(&self, request: &Request, incoming: &Incoming) -> Res<Response> {
        let mut messages = Vec::new();
        for part in &incoming.parts {
            match part {
                Part::Act(act) => match &act.what {
                    What::Start => messages.extend(login::page(&self.company_name()?)),
                    What::Login(login) => return self.log_in(request, incoming, login),
                    What::Logout => messages.extend(login::page(&self.company_name()?)),
                    What::CloseDialog => messages.extend(login::close_dialog()),
                    _ => return respond_with(401, login::dialog(&self.company_name()?)),
                },
                Part::Call(call) => {
                    messages.push(Message::refuse(&call.id, "session", login::ENDED));
                    messages.extend(login::dialog(&self.company_name()?));
                    return respond_with(401, messages);
                }
                Part::Complaint(_) => {}
            }
        }
        respond_with(200, messages)
    }

    /// Somebody who has a session logs out, or logs in again as another user.
    pub(super) fn change_user(
        &self,
        request: &Request,
        session: Session,
        incoming: &Incoming,
        act: &Act,
    ) -> Res<Response> {
        if let What::Login(login) = &act.what {
            return self.log_in(request, incoming, login);
        }
        self.sessions.revoke(session.id);
        let messages = login::page(&self.company_name()?);
        Ok(respond_with(200, messages)?.header("Set-Cookie", &self.sessions.clear_cookie()))
    }

    fn log_in(&self, request: &Request, incoming: &Incoming, login: &Login) -> Res<Response> {
        let (user, seal) = match self.known_user(request, login) {
            Ok(known) => known,
            Err(Error::Invalid(text)) => {
                return respond_with(200, login::failed(&text, login.is_again));
            }
            Err(error) => return Err(error),
        };
        let (session, cookie) = self.sessions.create(request, user)?;
        self.desks.sweep(|id| self.sessions.is_live(id));
        let desk = self.desks.of(session.id);
        desk.seal(&seal);
        let secrets = Secrets::default();
        let ask = Ask {
            views: self.views(),
            rid: &incoming.rid,
            here: Place::Home,
            main: &Json::Null,
            dialog: &Json::Null,
            desk,
            secrets: &secrets,
        };
        let reply = lock(&self.shared.db).run(&Ctx::at(self.channel, user), |tx| {
            let mut reply = Reply::new();
            login::enter(&ask, tx, &mut reply, login.is_again)?;
            Ok(reply)
        })?;
        let body = body_of(&reply.into_messages(&incoming.rid));
        Ok(Response::json(200, body).header("Set-Cookie", &cookie))
    }

    /// The user with this password, and the seal for the session. The database is free while the password is checked.
    /// Somebody who may not enter the administration hears the same as with a wrong password, as late, and it counts as
    /// one. So nobody can try out there which passwords are right.
    fn known_user(&self, request: &Request, login: &Login) -> Res<(i64, String)> {
        let account = login.login.trim();
        // First the gate, so a full one doesn't count as a wrong password.
        let _pass = self.shared.gate.enter()?;
        self.shared.guard.attempt(account, request.peer)?;
        let known = lock(&self.shared.db).run(&Ctx::system(), |tx| {
            let active = field("active").eq(true).and(field("is_outsider").eq(false));
            let Some(id) = tx.find("res.users", field("login").eq(account).and(active))? else {
                return Ok(None);
            };
            // Nobody logs in as the system itself, even if somebody has given it a password.
            if id == tx.uid() {
                return Ok(None);
            }
            let may_enter = self.channel == Channel::Office || tx.is_admin(id)?;
            Ok(Some((id, tx.text("res.users", id, "password")?, may_enter)))
        })?;
        let hash = known.as_ref().map(|(_, hash, _)| hash.as_str());
        let fits = matches(&login.password, hash, self.shared.rules.hash_rounds)?;
        match known {
            Some((id, hash, true)) if fits => {
                self.shared.guard.succeeded(account, request.peer);
                Ok((id, seal(&hash)))
            }
            _ => Err(Error::Invalid(login::WRONG.to_string())),
        }
    }

    pub(super) fn dialog_secrets(
        &self,
        request: &Request,
        user: i64,
        view: &DialogView,
        dialog: &Json,
    ) -> Res<Secrets> {
        let mut secrets = Secrets::default();
        for param in &view.params {
            let path = format!("/answers/{}", param.name);
            let password = dialog.path(&path).and_then(|it| it.as_str()).unwrap_or("");
            match param.kind {
                ParamKind::CurrentPassword => {
                    // Whoever finds an open screen must not guess on.
                    let account = format!("#{user}");
                    let _pass = self.shared.gate.enter()?;
                    self.shared.guard.attempt(&account, request.peer)?;
                    let hash = lock(&self.shared.db)
                        .run(&Ctx::system(), |tx| tx.text("res.users", user, "password"))?;
                    if !matches(password, Some(&hash), self.shared.rules.hash_rounds)? {
                        return Err(Error::Invalid("지금 비밀번호가 맞지 않습니다.".to_string()));
                    }
                    self.shared.guard.succeeded(&account, request.peer);
                }
                ParamKind::NewPassword => {
                    check_new(password)?;
                    let _pass = self.shared.gate.enter()?;
                    secrets.put(&param.name, hash(password, self.shared.rules.hash_rounds)?);
                }
                _ => {}
            }
        }
        Ok(secrets)
    }

    /// What the login screen shows before anybody is known.
    fn company_name(&self) -> Res<String> {
        lock(&self.shared.db).run(&Ctx::system(), |tx| {
            match tx.find(COMPANY, mkernel::Domain::All)? {
                Some(id) => tx.label(COMPANY, id),
                None => Ok(String::new()),
            }
        })
    }
}

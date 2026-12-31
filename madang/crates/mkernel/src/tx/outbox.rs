//! What waits for a connector to carry it outside. It is written in the same transaction as the work that it is about, and
//! nothing is sent from here.

use super::Tx;
use super::messages::{Letter, Way, is_line};
use super::notices::{NOTICES, notices};
use super::record::Sent;
use crate::def::rules::Access;
use crate::domain::{Domain, field};
use crate::system::SYSTEM_USER;
use crate::vals;
use crate::value::Value;
use mbase::crypto::{random_bytes, same_bytes, to_hex};
use mbase::{DateTime, Error, Res};

pub(super) const MODEL: &str = "mail.outbox";
pub(super) const MARK_BYTES: usize = 16;
/// How long a connector may take. After that nobody knows whether the message went.
const LEASE_SECS: i64 = 300;
const MAX_TRIES: i64 = 10;
/// How long a message waits before somebody should look whether the connector runs.
const LONG_SECS: i64 = 600;
const MAX_REASON: usize = 200;

/// What became of a message to the outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Waiting,
    Taken,
    Sent,
    /// Nobody knows. It is never sent again by itself, a person decides with `Tx::settle_message`.
    Unsure,
    /// After the last try, or when the connector has said that another would be of no use.
    Failed,
    /// Whoever wrote it had lost the right by the time that it was to go.
    Refused,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sending {
    pub state: State,
    /// What the connector said about the last try.
    pub reason: String,
}

/// What a connector carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Letter,
    /// Tells a user in their chat that something has happened to a record. Has only a subject, and nobody answers it.
    Notice,
}

/// A message in the hands of a connector.
#[derive(Debug, Clone, PartialEq)]
pub struct Parcel {
    pub kind: Kind,
    pub no: i64,
    pub mark: String,
    /// Which try this is, counted from 1.
    pub attempt: i64,
    pub model: String,
    pub id: i64,
    pub letter: Letter,
    /// The part of the address to answer to that tells this letter from others. It can be read this once.
    pub reply: String,
    /// The connector says what happened before this.
    pub until: DateTime,
}

/// What a connector says about a parcel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Sent,
    /// Certainly not sent.
    Failed,
    /// Certainly not sent, and trying again would be of no use.
    Hopeless,
    Unsure,
}

/// What a person says about a message of which nobody knows whether it went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Settle {
    Sent,
    Again,
}

impl State {
    fn read(text: &str) -> State {
        match text {
            "waiting" => State::Waiting,
            "taken" => State::Taken,
            "sent" => State::Sent,
            "failed" => State::Failed,
            "refused" => State::Refused,
            _ => State::Unsure,
        }
    }
}

impl Tx<'_> {
    pub(super) fn queue(&mut self, message: i64, company: i64) -> Res<()> {
        let vals = vals! {
            "message_id" => message,
            "company_id" => company,
            "user_id" => self.uid,
            "state" => "waiting",
            "mark" => to_hex(&random_bytes(MARK_BYTES)?),
        };
        self.op(|tx| tx.sudo(|tx| tx.create(MODEL, vals)))?;
        Ok(())
    }

    /// Hands the oldest messages to the connection, each to one connection only. Whoever wrote one must still have the right
    /// to send it.
    pub fn take_messages(&mut self, connection: i64, limit: usize) -> Res<Vec<Parcel>> {
        let models = self.tasks_of(connection, "send/")?;
        self.note_seen(connection)?;
        let Some(company) = self.company else {
            return Ok(Vec::new());
        };
        self.give_up_late(company)?;
        let now = self.now;
        let waiting = field("state")
            .eq("waiting")
            .and(field("company_id").eq(company))
            .and(carried(models))
            .and(
                field("not_before")
                    .is_empty()
                    .or(field("not_before").le(now)),
            );
        let mut parcels = Vec::new();
        for no in self.sudo(|tx| tx.search(MODEL, waiting))? {
            if parcels.len() >= limit {
                break;
            }
            parcels.extend(self.hand_over(connection, no)?);
        }
        if let Some(last) = parcels.last() {
            let last = Sent {
                no: last.no,
                mark: last.mark.clone(),
                attempt: last.attempt,
            };
            self.note_given(connection, &last)?;
        }
        Ok(parcels)
    }

    /// Notes what became of a parcel, any number of times. `false` if the connection has no such parcel in its hands.
    pub fn end_parcel(
        &mut self,
        connection: i64,
        (no, mark, attempt): (i64, &str, i64),
        end: End,
        reason: &str,
    ) -> Res<bool> {
        self.tasks_of(connection, "send/")?;
        if !is_line(reason) || reason.chars().count() > MAX_REASON {
            return Err(Error::Invalid(format!(
                "'reason'은 {MAX_REASON}자까지의 한 줄이어야 합니다."
            )));
        }
        let own = field("id")
            .eq(no)
            .and(field("connection_id").eq(connection))
            .and(field("tries").eq(attempt));
        let state = self.sudo(|tx| {
            let Some(no) = tx.find(MODEL, own)? else {
                return Ok(None);
            };
            let known = tx.text(MODEL, no, "mark")?;
            let is_same = same_bytes(known.as_bytes(), mark.as_bytes());
            let state = tx.text(MODEL, no, "state")?;
            Ok(is_same.then(|| State::read(&state)))
        })?;
        let now = self.now;
        let vals = match (state, end) {
            (None | Some(State::Refused), _) => return Ok(false),
            (Some(State::Sent), End::Sent) => return Ok(true),
            (Some(State::Sent), _) => return Ok(false),
            // Also when a person has said "again" meanwhile: then it must not go a second time.
            (Some(_), End::Sent) => vals! { "state" => "sent", "reason" => reason },
            // An answer that was lost, or one that comes after a person has decided.
            (Some(State::Waiting | State::Failed), _) => return Ok(true),
            (Some(_), End::Unsure) => vals! { "state" => "unsure", "reason" => reason },
            (Some(_), End::Hopeless) => vals! { "state" => "failed", "reason" => reason },
            (Some(_), End::Failed) if attempt >= MAX_TRIES => {
                vals! { "state" => "failed", "reason" => reason }
            }
            (Some(_), End::Failed) => {
                let minutes = attempt.saturating_mul(attempt);
                let next = now.add_secs(minutes.saturating_mul(60))?;
                vals! { "state" => "waiting", "not_before" => next, "reason" => reason }
            }
        };
        self.op(|tx| tx.sudo(|tx| tx.write(MODEL, &[no], vals)))?;
        Ok(true)
    }

    /// Decides about a message that may or may not have gone, or that didn't go. For whoever may send from the record.
    pub fn settle_message(&mut self, model: &str, id: i64, message: i64, how: Settle) -> Res<()> {
        self.check_person()?;
        self.check_sender(model, id)?;
        let companies = self.companies.clone();
        let own = field("message_id")
            .eq(message)
            .and(field("message_id.model").eq(model))
            .and(field("message_id.res_id").eq(id))
            .and(field("company_id").is_in(companies));
        let found = self.sudo(|tx| tx.find(MODEL, own))?;
        let state = match found {
            Some(no) => Some((no, self.sending(no)?.state)),
            None => None,
        };
        let Some((no, State::Unsure | State::Failed | State::Refused)) = state else {
            return Err(Error::Invalid(
                "정할 것이 없는 메시지입니다. 화면을 새로 고치십시오.".to_string(),
            ));
        };
        let vals = match how {
            Settle::Sent => vals! { "state" => "sent" },
            // Whoever says it answers for it from now on.
            Settle::Again => {
                vals! { "state" => "waiting", "not_before" => Value::Null, "user_id" => self.uid }
            }
        };
        self.op(|tx| tx.sudo(|tx| tx.write(MODEL, &[no], vals)))
    }

    /// How many messages of all companies wait for long, and how many wait for a person to decide. For whoever looks after
    /// the connections, who learns nothing else of them.
    pub fn stuck_messages(&mut self) -> Res<(usize, usize)> {
        if !self.may("ir.connection", Access::Update)? {
            return Err(Error::Access("바깥 연결을 볼 권한이 없습니다.".to_string()));
        }
        let long_ago = self.now.add_secs(LONG_SECS.saturating_neg())?;
        let late = self.now.add_secs(LEASE_SECS.saturating_neg())?;
        let since = field("message_id.date")
            .le(long_ago)
            .or(notices().and(field("not_before").le(long_ago)));
        let waiting = field("state").eq("waiting").and(since);
        let undecided = field("state")
            .is_in(["unsure", "failed", "refused"].map(Value::from).to_vec())
            .or(field("state").eq("taken").and(field("taken").le(late)))
            // Nobody has to do anything about a notice. It is on "오늘" anyway.
            .and(notices().negate());
        self.sudo(|tx| Ok((tx.count(MODEL, waiting)?, tx.count(MODEL, undecided)?)))
    }

    /// What became of a message, or nothing if it came from outside.
    pub(super) fn sending_of(&mut self, message: i64) -> Res<Option<Sending>> {
        let own = field("message_id").eq(message);
        match self.sudo(|tx| tx.find(MODEL, own))? {
            Some(no) => Ok(Some(self.sending(no)?)),
            None => Ok(None),
        }
    }

    fn sending(&mut self, no: i64) -> Res<Sending> {
        let now = self.now;
        self.sudo(|tx| {
            let state = State::read(&tx.text(MODEL, no, "state")?);
            let taken = tx.datetime(MODEL, no, "taken")?;
            let is_late = taken.is_none_or(|taken| now.secs_since(taken) >= LEASE_SECS);
            Ok(Sending {
                state: if state == State::Taken && is_late {
                    State::Unsure
                } else {
                    state
                },
                reason: tx.text(MODEL, no, "reason")?,
            })
        })
    }

    /// There is no clock that would do this at the right moment, so it is done when somebody comes.
    fn give_up_late(&mut self, company: i64) -> Res<()> {
        let since = self.now.add_secs(LEASE_SECS.saturating_neg())?;
        let late = field("state")
            .eq("taken")
            .and(field("company_id").eq(company))
            .and(field("taken").le(since));
        let late = self.sudo(|tx| tx.search(MODEL, late))?;
        if late.is_empty() {
            return Ok(());
        }
        let vals = vals! { "state" => "unsure", "reason" => "연결 프로그램이 답하지 않았습니다." };
        self.op(|tx| tx.sudo(|tx| tx.write(MODEL, &late, vals)))
    }

    fn hand_over(&mut self, connection: i64, no: i64) -> Res<Option<Parcel>> {
        if self.sudo(|tx| tx.link(MODEL, no, "message_id"))?.is_none() {
            return self.hand_over_notice(connection, no);
        }
        let (message, model, id, user) = self.sudo(|tx| {
            let message = tx.need_link(MODEL, no, "message_id")?;
            Ok((
                message,
                tx.text("mail.message", message, "model")?,
                tx.int("mail.message", message, "res_id")?,
                tx.need_link(MODEL, no, "user_id")?,
            ))
        })?;
        let company = self.company;
        match self.as_user(user, company, |tx| tx.check_sender(&model, id)) {
            Ok(()) => {}
            Err(Error::Access(_) | Error::NotFound(_)) => {
                let vals = vals! {
                    "state" => "refused",
                    "reason" => "보낸 사람에게 이제 보낼 권한이 없습니다.",
                };
                self.op(|tx| tx.sudo(|tx| tx.write(MODEL, &[no], vals)))?;
                return Ok(None);
            }
            Err(error) => return Err(error),
        }
        self.op(|tx| {
            tx.sudo(|tx| {
                let (attempt, until) = tx.give(connection, no)?;
                let reply = tx.new_address(message)?;
                Ok(Some(Parcel {
                    kind: Kind::Letter,
                    no,
                    mark: tx.text(MODEL, no, "mark")?,
                    attempt,
                    model,
                    id,
                    letter: Letter {
                        way: Way::Out,
                        other: tx.text("mail.message", message, "receiver")?,
                        subject: tx.text("mail.message", message, "subject")?,
                        body: tx.text("mail.message", message, "body")?,
                    },
                    reply,
                    until,
                }))
            })
        })
    }

    fn hand_over_notice(&mut self, connection: i64, no: i64) -> Res<Option<Parcel>> {
        let Some(notice) = self.notice_of(no)? else {
            let vals = vals! {
                "state" => "refused",
                "is_over" => true,
                "reason" => "받을 사람이 이미 봤거나 이제 볼 수 없습니다.",
            };
            self.op(|tx| tx.sudo(|tx| tx.write(MODEL, &[no], vals)))?;
            return Ok(None);
        };
        self.op(|tx| {
            tx.sudo(|tx| {
                let (attempt, until) = tx.give(connection, no)?;
                Ok(Some(Parcel {
                    kind: Kind::Notice,
                    no,
                    mark: tx.text(MODEL, no, "mark")?,
                    attempt,
                    model: notice.model,
                    id: notice.id,
                    letter: Letter {
                        way: Way::Out,
                        other: notice.to,
                        subject: notice.about,
                        body: String::new(),
                    },
                    reply: String::new(),
                    until,
                }))
            })
        })
    }

    /// Gives which try this is and until when the connector has to answer.
    fn give(&mut self, connection: i64, no: i64) -> Res<(i64, DateTime)> {
        let (now, until) = (self.now, self.now.add_secs(LEASE_SECS)?);
        let attempt = self.int(MODEL, no, "tries")?.saturating_add(1);
        let vals = vals! {
            "state" => "taken",
            "connection_id" => connection,
            "tries" => attempt,
            "taken" => now,
        };
        self.write(MODEL, &[no], vals)?;
        Ok((attempt, until))
    }

    /// A person writes to the outside, never the program by itself. An answer to whatever comes in could go round forever.
    pub(super) fn check_person(&self) -> Res<()> {
        if self.uid == SYSTEM_USER || self.receiving {
            return Err(Error::Bug(
                "only a person sends something outside".to_string(),
            ));
        }
        Ok(())
    }

    fn need_link(&mut self, model: &str, id: i64, name: &str) -> Res<i64> {
        self.link(model, id, name)?
            .ok_or_else(|| Error::Bug(format!("{model} #{id} has no {name}")))
    }
}

/// What a connection with these models among its tasks carries.
pub(super) fn carried(models: Vec<String>) -> Domain {
    let has_notices = models.iter().any(|it| it == NOTICES);
    let models: Vec<Value> = models.into_iter().map(Value::from).collect();
    let letters = field("message_id.model").is_in(models);
    if has_notices {
        letters.or(notices())
    } else {
        letters
    }
}

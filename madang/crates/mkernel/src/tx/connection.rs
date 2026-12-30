//! The connector that calls: who it is, and whether it may do what it asks for.

use super::{Ctx, Tx};
use crate::def::rules::Access;
use crate::domain::field;
use crate::vals;
use crate::vals::Vals;
use crate::value::Value;
use mbase::crypto::{from_hex, random_bytes, same_bytes, sha256, to_hex};
use mbase::{Error, Res};

const MODEL: &str = "ir.connection";
const TOKEN_BYTES: usize = 32;
/// So that people and programs that look for secrets in files know it for one. The letter tells it from the token of a
/// directory.
const START: &str = "madang_c";
/// A connector that asks every few seconds must not write every few seconds.
const SEEN_SECS: i64 = 60;

impl Tx<'_> {
    /// Gives the connection a new token, which can be read this once, and ends the one before.
    pub fn new_token(&mut self, connection: i64) -> Res<String> {
        let token = format!(
            "{START}{connection}_{}",
            to_hex(&random_bytes(TOKEN_BYTES)?)
        );
        let hash = to_hex(&sha256(token.as_bytes()));
        let vals = vals! { "token_hash" => hash, "token_made" => self.now };
        self.set_token(connection, vals)?;
        Ok(token)
    }

    pub fn drop_token(&mut self, connection: i64) -> Res<()> {
        let vals = vals! { "token_hash" => "", "token_made" => Value::Null };
        self.set_token(connection, vals)
    }

    /// Nobody may see the hash, not even whoever may make a new token.
    fn set_token(&mut self, connection: i64, vals: Vals) -> Res<()> {
        if !self.may_record(MODEL, connection, Access::Update)? {
            return Err(Error::Access(
                "이 연결의 토큰을 바꿀 권한이 없습니다.".to_string(),
            ));
        }
        self.op(|tx| tx.sudo(|tx| tx.write(MODEL, &[connection], vals)))
    }

    /// Whom the connector works as, if this is the token of an active connection.
    pub fn connected(&mut self, connection: i64, token: &str) -> Res<Option<Ctx>> {
        self.sudo(|tx| {
            if !tx.exists(MODEL, connection)? || !tx.flag(MODEL, connection, "active")? {
                return Ok(None);
            }
            let known = tx.text(MODEL, connection, "token_hash")?;
            if known.is_empty() || !same_bytes(&from_hex(&known)?, &sha256(token.as_bytes())) {
                return Ok(None);
            }
            let company = tx.link(MODEL, connection, "company_id")?;
            let user = tx.link(MODEL, connection, "user_id")?;
            Ok(user
                .zip(company)
                .map(|(user, company)| Ctx::user(user).company(company)))
        })
    }

    /// Nobody but its own account works for a connection.
    pub(super) fn check_own(&mut self, connection: i64) -> Res<()> {
        let own = field("id")
            .eq(connection)
            .and(field("user_id").eq(self.uid));
        match self.sudo(|tx| tx.find(MODEL, own))? {
            Some(_) => Ok(()),
            None => Err(Error::Access("이 연결의 계정이 아닙니다.".to_string())),
        }
    }

    /// The names of what the connection may do that begin like this. Nothing while it has stopped.
    pub(super) fn tasks_of(&mut self, connection: i64, start: &str) -> Res<Vec<String>> {
        self.check_own(connection)?;
        if let Some(why) = self.stopped(connection)? {
            return Err(Error::Access(why));
        }
        self.sudo(|tx| {
            let mut names = Vec::new();
            for task in tx.links(MODEL, connection, "task_ids")? {
                let name = tx.text("ir.task", task, "name")?;
                if let Some(rest) = name.strip_prefix(start) {
                    names.push(rest.to_string());
                }
            }
            Ok(names)
        })
    }

    pub(super) fn note_seen(&mut self, connection: i64) -> Res<()> {
        let now = self.now;
        self.op(|tx| {
            tx.sudo(|tx| {
                let last = tx.datetime(MODEL, connection, "last_seen")?;
                if last.is_none_or(|last| now.secs_since(last) >= SEEN_SECS) {
                    tx.set(MODEL, connection, "last_seen", now)?;
                }
                Ok(())
            })
        })
    }

    /// Whether anybody would carry this away.
    pub(super) fn has_carrier(&mut self, company: i64, model: &str) -> Res<bool> {
        let task = format!("send/{model}");
        let ready = field("company_id")
            .eq(company)
            .and(field("token_made").is_set())
            .and(field("task_ids.name").eq(task));
        self.sudo(|tx| Ok(tx.find(MODEL, ready)?.is_some()))
    }
}

/// The connection that a token claims to be of. Whoever guesses tokens of one is slowed down for that one.
pub fn claimed_connection(token: &str) -> Option<i64> {
    let (connection, _) = token.strip_prefix(START)?.split_once('_')?;
    connection.parse().ok()
}

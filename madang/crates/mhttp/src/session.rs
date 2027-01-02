use crate::request::Request;
use mbase::crypto::{random_bytes, sha256, to_hex};
use mbase::platform::lock;
use mbase::{Clock, DateTime, Res};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

const COOKIE: &str = "madang_session";
/// Browsers take a cookie with this prefix only from this very host and only through https. Without it, another site under
/// the same domain could sign the user in as someone else.
const HOST_PREFIX: &str = "__Host-";
const TOKEN_BYTES: usize = 32;
const MAX_PER_USER: usize = 10;

#[derive(Debug, Clone, Copy)]
pub struct SessionRules {
    /// The name of the cookie. Two servers on one host need two names, since browsers don't keep the cookies of two ports
    /// apart: with one name, a login at one server would push out that at the other.
    pub cookie: &'static str,
    /// Without a request for this long, a session ends.
    pub idle_secs: i64,
    /// However much it is used, a session ends after this.
    pub total_secs: i64,
    /// Makes the cookie `Secure` and binds it to this host. Set it if browsers reach the server through https.
    pub is_https: bool,
}

impl Default for SessionRules {
    fn default() -> SessionRules {
        SessionRules {
            cookie: COOKIE,
            idle_secs: 8 * 3600,
            total_secs: 24 * 3600,
            is_https: false,
        }
    }
}

/// `id` stays the same when the token changes, is not secret and is never used again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Session {
    pub id: u64,
    pub user: i64,
    /// Where this login is good, for a server with more than one door. 0 for one that has no such thing.
    pub place: i64,
}

#[derive(Debug, Clone, Copy)]
struct Record {
    session: Session,
    created: DateTime,
    seen: DateTime,
}

#[derive(Debug, Default)]
struct Table {
    last_id: u64,
    /// By the SHA-256 of the token. The token itself is only in the browser.
    by_hash: BTreeMap<[u8; 32], Record>,
}

/// Who is signed in. It lives in memory, so a restart signs everyone out.
#[derive(Debug)]
pub struct Sessions {
    clock: Arc<Clock>,
    rules: SessionRules,
    table: Mutex<Table>,
}

impl Sessions {
    pub fn new(clock: Arc<Clock>, rules: SessionRules) -> Sessions {
        Sessions {
            clock,
            rules,
            table: Mutex::new(Table::default()),
        }
    }

    /// Starts a session after a successful login and ends the one that `request` came with. The text is for `Set-Cookie`.
    pub fn create(&self, request: &Request, user: i64) -> Res<(Session, String)> {
        if let Some(old) = request.cookie(&self.cookie_name()) {
            lock(&self.table).by_hash.remove(&sha256(old.as_bytes()));
        }
        let (session, token) = self.open(user, 0)?;
        Ok((session, self.cookie(&token, self.rules.total_secs)))
    }

    /// The same for a program that keeps the token itself. The text is the token.
    pub fn open(&self, user: i64, place: i64) -> Res<(Session, String)> {
        let token = to_hex(&random_bytes(TOKEN_BYTES)?);
        let now = self.clock.now();
        let mut table = lock(&self.table);
        table.by_hash.retain(|_, record| self.is_alive(record, now));
        table.make_room(user);
        table.last_id = table.last_id.saturating_add(1);
        let session = Session {
            id: table.last_id,
            user,
            place,
        };
        let record = Record {
            session,
            created: now,
            seen: now,
        };
        table.by_hash.insert(sha256(token.as_bytes()), record);
        Ok((session, token))
    }

    /// The live session of `request`, which counts as used now.
    pub fn find(&self, request: &Request) -> Option<Session> {
        self.of_token(request.cookie(&self.cookie_name())?)
    }

    /// The same by a token of `open`.
    pub fn of_token(&self, token: &str) -> Option<Session> {
        let hash = sha256(token.as_bytes());
        let now = self.clock.now();
        let mut table = lock(&self.table);
        let record = table.by_hash.get_mut(&hash)?;
        if !self.is_alive(record, now) {
            table.by_hash.remove(&hash);
            return None;
        }
        record.seen = now;
        Some(record.session)
    }

    /// Gives the session a new token, for example when its rights change. The old one stops working at once.
    /// `None` if the session is over. The text is for `Set-Cookie`.
    pub fn rotate(&self, id: u64) -> Res<Option<String>> {
        let token = to_hex(&random_bytes(TOKEN_BYTES)?);
        let now = self.clock.now();
        let mut table = lock(&self.table);
        let Some(record) = table.take(id).filter(|record| self.is_alive(record, now)) else {
            return Ok(None);
        };
        table.by_hash.insert(sha256(token.as_bytes()), record);
        let left = self
            .rules
            .total_secs
            .saturating_sub(now.secs_since(record.created));
        Ok(Some(self.cookie(&token, left)))
    }

    pub fn revoke(&self, id: u64) {
        lock(&self.table).take(id);
    }

    /// Ends the sessions of a user, for example after a new password. `keep` is the one that asked for it.
    pub fn revoke_user(&self, user: i64, keep: Option<u64>) {
        lock(&self.table)
            .by_hash
            .retain(|_, record| record.session.user != user || Some(record.session.id) == keep);
    }

    /// Whether the application still needs what it keeps for this session.
    pub fn is_live(&self, id: u64) -> bool {
        let now = self.clock.now();
        lock(&self.table)
            .by_hash
            .values()
            .any(|record| record.session.id == id && self.is_alive(record, now))
    }

    /// The `Set-Cookie` that makes the browser forget its token.
    pub fn clear_cookie(&self) -> String {
        self.cookie("", 0)
    }

    fn is_alive(&self, record: &Record, now: DateTime) -> bool {
        now.secs_since(record.seen) < self.rules.idle_secs
            && now.secs_since(record.created) < self.rules.total_secs
    }

    fn cookie_name(&self) -> String {
        let prefix = if self.rules.is_https { HOST_PREFIX } else { "" };
        format!("{prefix}{}", self.rules.cookie)
    }

    fn cookie(&self, token: &str, max_age: i64) -> String {
        let name = self.cookie_name();
        let secure = if self.rules.is_https { "; Secure" } else { "" };
        format!("{name}={token}; Path=/; Max-Age={max_age}; HttpOnly; SameSite=Strict{secure}")
    }
}

impl Table {
    fn take(&mut self, id: u64) -> Option<Record> {
        let hash = self
            .by_hash
            .iter()
            .find(|(_, record)| record.session.id == id)
            .map(|(hash, _)| *hash)?;
        self.by_hash.remove(&hash)
    }

    /// Ends the session of `user` that was used longest ago if there are too many.
    fn make_room(&mut self, user: i64) {
        let own = |record: &&Record| record.session.user == user;
        if self.by_hash.values().filter(own).count() < MAX_PER_USER {
            return;
        }
        let oldest = self
            .by_hash
            .values()
            .filter(own)
            .min_by_key(|record| (record.seen, record.session.id));
        if let Some(id) = oldest.map(|record| record.session.id) {
            self.take(id);
        }
    }
}

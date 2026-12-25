//! Hashes of passwords. Making one takes a quarter of a second on purpose, so it never happens while the database is
//! locked, and only a few times at once.

use mbase::crypto::{from_hex, pbkdf2_sha256, random_bytes, same_bytes, to_hex};
use mbase::platform::lock;
use mbase::{Error, Res};
use std::collections::BTreeMap;
use std::sync::Mutex;

pub const ROUNDS: u32 = 600_000;
const SCHEME: &str = "pbkdf2-sha256";
const SALT_BYTES: usize = 16;
const KEY_BYTES: usize = 32;
pub(crate) const MIN_CHARS: usize = 8;
const MAX_CHARS: usize = 256;

/// The text for `res.users.password`. `rounds` is `ROUNDS`, but tests take fewer.
pub fn hash(password: &str, rounds: u32) -> Res<String> {
    let salt = random_bytes(SALT_BYTES)?;
    let key = pbkdf2_sha256(password.as_bytes(), &salt, rounds, KEY_BYTES)?;
    Ok(format!(
        "{SCHEME}${rounds}${}${}",
        to_hex(&salt),
        to_hex(&key)
    ))
}

/// Without a hash it still takes the same time, so nobody learns which accounts exist.
pub fn matches(password: &str, hash: Option<&str>, rounds: u32) -> Res<bool> {
    let known = hash.and_then(split);
    let (rounds, salt, key) = known.unwrap_or((rounds, vec![0; SALT_BYTES], Vec::new()));
    let found = pbkdf2_sha256(password.as_bytes(), &salt, rounds, KEY_BYTES)?;
    Ok(same_bytes(&found, &key))
}

fn split(hash: &str) -> Option<(u32, Vec<u8>, Vec<u8>)> {
    let parts: Vec<&str> = hash.split('$').collect();
    let [scheme, rounds, salt, key] = parts.as_slice() else {
        return None;
    };
    let rounds = rounds.parse().ok().filter(|_| *scheme == SCHEME)?;
    Some((rounds, from_hex(salt).ok()?, from_hex(key).ok()?))
}

/// What a new password has to be.
pub fn check_new(password: &str) -> Res<()> {
    let length = password.chars().count();
    if (MIN_CHARS..=MAX_CHARS).contains(&length) {
        return Ok(());
    }
    Err(Error::Invalid(format!(
        "비밀번호는 {MIN_CHARS}자 이상 {MAX_CHARS}자 이하여야 합니다."
    )))
}

/// Lets a few hashes be made at the same time and refuses the rest.
#[derive(Debug)]
pub struct Gate {
    limit: usize,
    running: Mutex<usize>,
}

/// A place at the gate. Dropping it makes room for the next one.
#[derive(Debug)]
pub struct Pass<'a> {
    gate: &'a Gate,
}

impl Gate {
    pub fn new(limit: usize) -> Gate {
        Gate {
            limit,
            running: Mutex::new(0),
        }
    }

    pub fn enter(&self) -> Res<Pass<'_>> {
        let mut running = lock(&self.running);
        if *running >= self.limit {
            return Err(Error::Invalid(
                "지금 로그인이 많습니다. 잠시 뒤에 다시 시도하십시오.".to_string(),
            ));
        }
        *running = running.saturating_add(1);
        Ok(Pass { gate: self })
    }
}

impl Drop for Pass<'_> {
    fn drop(&mut self) {
        let mut running = lock(&self.gate.running);
        *running = running.saturating_sub(1);
    }
}

/// The hashes of new passwords by the name of their param.
#[derive(Default)]
pub struct Secrets {
    hashes: BTreeMap<String, String>,
}

impl Secrets {
    pub fn put(&mut self, param: &str, hash: String) {
        self.hashes.insert(param.to_string(), hash);
    }

    pub fn is_empty(&self) -> bool {
        self.hashes.is_empty()
    }

    pub fn hash_of(&self, param: &str) -> Option<&str> {
        self.hashes.get(param).map(|hash| hash.as_str())
    }
}

/// Without the hashes, so they don't get into a log.
impl std::fmt::Debug for Secrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Secrets({})", self.hashes.len())
    }
}

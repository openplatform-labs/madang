use crate::network::network;
use mbase::crypto::sha256;
use mbase::platform::lock;
use mbase::{Clock, Error, Res};
use std::collections::BTreeMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};

/// Keys that one table may hold. Under attack the ones with the fewest failures go first.
const MAX_KEYS: usize = 10_000;

/// Slows down guessing. Each failed login costs some time, and once a key owes too much it has to wait. The limit for one
/// account from one address is tight. The two others are wide, and the one for an account doesn't count where its owner
/// has logged in before. So guessers with many addresses can't lock the owner out.
#[derive(Debug)]
pub struct LoginGuard {
    clock: Arc<Clock>,
    tables: Mutex<Tables>,
}

#[derive(Debug)]
struct Tables {
    /// For an account from one address, for the address, and for the account.
    limits: [Limit; 3],
    /// Accounts with an address they have logged in from, and when that last was.
    known: BTreeMap<Key, i64>,
}

impl LoginGuard {
    pub fn new(clock: Arc<Clock>) -> LoginGuard {
        let pair = Limit::new(5, 60);
        let address = Limit::new(20, 15);
        let account = Limit::new(50, 10);
        LoginGuard {
            clock,
            tables: Mutex::new(Tables {
                limits: [pair, address, account],
                known: BTreeMap::new(),
            }),
        }
    }

    /// Call it before checking a password. It counts as a failure until `succeeded`, so many attempts at once don't slip
    /// through. The error is for the user. `account` is what the user is found by, in the same spelling each time.
    pub fn attempt(&self, account: &str, peer: IpAddr) -> Res<()> {
        let now = self.clock.now().secs();
        let keys = keys(account, peer);
        let [pair_key, ..] = &keys;
        let mut tables = lock(&self.tables);
        // The last limit is the one for the account.
        let counted = if tables.known.contains_key(pair_key) {
            2
        } else {
            3
        };
        let limits = &mut tables.limits;
        let waits = limits
            .iter_mut()
            .zip(&keys)
            .take(counted)
            .map(|(limit, key)| limit.wait(key, now));
        let wait = waits.max().unwrap_or(0);
        if wait > 0 {
            return Err(Error::Invalid(format!(
                "로그인 시도가 많습니다. {wait}초 뒤에 다시 시도하십시오."
            )));
        }
        for (limit, key) in limits.iter_mut().zip(&keys).take(counted) {
            limit.charge(key, now);
        }
        Ok(())
    }

    /// Forgets the failures of this account from this address. Elsewhere it only takes back its own attempt, or someone
    /// with an account could go on guessing others from there.
    pub fn succeeded(&self, account: &str, peer: IpAddr) {
        let now = self.clock.now().secs();
        let [pair_key, address_key, account_key] = keys(account, peer);
        let mut tables = lock(&self.tables);
        let is_known = tables.known.contains_key(&pair_key);
        let [pair, address, account] = &mut tables.limits;
        pair.clears_at.remove(&pair_key);
        address.refund(&address_key);
        if !is_known {
            account.refund(&account_key);
            if tables.known.len() >= MAX_KEYS {
                drop_least(&mut tables.known);
            }
        }
        tables.known.insert(pair_key, now);
    }
}

type Key = [u8; 32];

/// `burst` failures are free, then one more each `secs`.
#[derive(Debug)]
struct Limit {
    burst: i64,
    secs: i64,
    /// When the failures of a key are forgotten. Each one moves this `secs` further away.
    clears_at: BTreeMap<Key, i64>,
}

impl Limit {
    fn new(burst: i64, secs: i64) -> Limit {
        Limit {
            burst,
            secs,
            clears_at: BTreeMap::new(),
        }
    }

    /// How long until the failures of `key` are forgotten. A full burst is the most that can be. If it is more, the clock was
    /// set back, and the entry has to follow or the key would stay locked until the old time comes again.
    fn debt(&mut self, key: &Key, now: i64) -> i64 {
        let most = self.burst.saturating_mul(self.secs);
        let Some(clears_at) = self.clears_at.get_mut(key) else {
            return 0;
        };
        *clears_at = (*clears_at).min(now.saturating_add(most));
        clears_at.saturating_sub(now).max(0)
    }

    fn wait(&mut self, key: &Key, now: i64) -> i64 {
        let free = self.burst.saturating_sub(1).saturating_mul(self.secs);
        self.debt(key, now).saturating_sub(free).max(0)
    }

    fn charge(&mut self, key: &Key, now: i64) {
        let debt = self.debt(key, now);
        let clears_at = now.saturating_add(debt).saturating_add(self.secs);
        if !self.clears_at.contains_key(key) && self.clears_at.len() >= MAX_KEYS {
            self.make_room(now);
        }
        self.clears_at.insert(*key, clears_at);
    }

    fn refund(&mut self, key: &Key) {
        if let Some(clears_at) = self.clears_at.get_mut(key) {
            *clears_at = clears_at.saturating_sub(self.secs);
        }
    }

    fn make_room(&mut self, now: i64) {
        self.clears_at.retain(|_, clears_at| *clears_at > now);
        if self.clears_at.len() >= MAX_KEYS {
            drop_least(&mut self.clears_at);
        }
    }
}

/// Forgets the key with the earliest time.
fn drop_least(times: &mut BTreeMap<Key, i64>) {
    let least = times.iter().min_by_key(|(_, time)| **time);
    if let Some(key) = least.map(|(key, _)| *key) {
        times.remove(&key);
    }
}

/// Hashes, so that a long name takes no more room and no name stays in memory.
fn keys(account: &str, peer: IpAddr) -> [Key; 3] {
    let network = network(peer);
    let pair = format!("{network} {account}");
    [
        sha256(pair.as_bytes()),
        sha256(network.to_string().as_bytes()),
        sha256(account.as_bytes()),
    ]
}

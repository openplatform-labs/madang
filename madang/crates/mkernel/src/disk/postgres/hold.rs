//! How one program at a time holds the records.
//!
//! A lock of the session keeps a second program out, but it goes with the connection. So every transaction also names
//! its owner, and whoever comes in changes that first: what was sent before can't be written after that.

use super::shape::{self, FORMAT, cell};
use super::values::{number, odd};
use mbase::crypto::random_bytes;
use mbase::{Error, platform};
use mpg::{Client, Place, Trouble};
use std::thread;
use std::time::Duration;

/// Any number will do, as long as nothing else in the database takes it.
const LOCK: i64 = 7_236_482_911;
const PAUSE: Duration = Duration::from_millis(100);

/// Which installation the database has to belong to.
pub(crate) enum Which {
    /// For tests: any, or a new one.
    Any,
    /// This one, or it is empty yet.
    New(String),
    /// This one.
    Known(String),
}

/// Why the records can't be had.
pub(super) enum Bar {
    /// It may be otherwise soon.
    Away(Error),
    /// Trying again would be wrong.
    Closed(Error),
}

impl From<Trouble> for Bar {
    fn from(trouble: Trouble) -> Bar {
        Bar::Away(Error::from(trouble))
    }
}

impl From<Error> for Bar {
    fn from(error: Error) -> Bar {
        Bar::Away(error)
    }
}

pub(super) struct Hold {
    place: Place,
    /// The names that this program has given itself. If the answer to a change got lost, it is one of the last two.
    owners: Vec<i64>,
}

impl Hold {
    pub fn new(place: Place) -> Hold {
        Hold {
            place,
            owners: Vec::new(),
        }
    }

    pub fn owner(&self) -> i64 {
        self.owners.last().copied().unwrap_or(0)
    }

    /// A connection that has the lock. A lock that the last program is just letting go of is waited for until `end`.
    pub fn connect(&mut self, end: i64) -> Result<Client, Bar> {
        let mut client = Client::connect(&self.place)?;
        check(&mut client)?;
        // The server may not have noticed yet that our last connection is gone.
        for owner in &self.owners {
            client.once(
                "select pg_terminate_backend(pid) from pg_stat_activity where usename = current_user \
                 and datname = current_database() and pid <> pg_backend_pid() and application_name = $1",
                &[Some(called(*owner))],
            )?;
        }
        client.end()?;
        loop {
            let got = client.simple(&format!("select pg_try_advisory_lock({LOCK})"))?;
            if cell(got.first().ok_or_else(odd)?, 0)? == "t" {
                return Ok(client);
            }
            if platform::now_millis() >= end {
                return Err(Bar::Away(Error::Storage(
                    "다른 프로그램이 이 PostgreSQL의 자료를 쓰고 있습니다.".to_string(),
                )));
            }
            thread::sleep(PAUSE);
        }
    }

    /// Takes a new name and shows it. The old one stays known, as the change of the owner may not come through.
    fn rename(&mut self, client: &mut Client) -> Result<i64, Bar> {
        let bytes = random_bytes(8)?.first_chunk::<8>().copied();
        let owner = i64::from_be_bytes(bytes.unwrap_or_default())
            .wrapping_abs()
            .max(1);
        self.owners.push(owner);
        client.once(
            "select set_config('application_name', $1, false)",
            &[Some(called(owner))],
        )?;
        client.end()?;
        Ok(owner)
    }

    /// At the start, inside of a transaction: takes the records from whoever had them. Gives the number of the last
    /// transaction.
    pub fn take(&mut self, client: &mut Client, which: &Which) -> Result<i64, Bar> {
        shape::begin(client, which)?;
        let owner = self.rename(client)?;
        client.once(
            "update madang_meta.state set owner = $1::bigint returning commits, format",
            &[Some(owner.to_string())],
        )?;
        let (rows, _) = client.end()?;
        let row = rows.first().ok_or_else(odd)?;
        if number(cell(row, 1)?)? != FORMAT {
            return Err(Bar::Closed(Error::Storage(
                "PostgreSQL의 자료가 이 프로그램이 모르는 형식입니다.".to_string(),
            )));
        }
        Ok(number(cell(row, 0)?)?)
    }

    /// After a lost connection: goes on only if nobody else has had the records. What was sent before has either been
    /// written when this returns, or never will be. Gives the number of the last transaction.
    pub fn retake(&mut self, client: &mut Client) -> Result<i64, Bar> {
        let known: Vec<String> = self.owners.iter().map(|owner| owner.to_string()).collect();
        let owner = self.rename(client)?;
        client.once(
            "update madang_meta.state set owner = $1::bigint where owner = any($2::bigint[]) returning commits",
            &[
                Some(owner.to_string()),
                Some(format!("{{{}}}", known.join(","))),
            ],
        )?;
        let (rows, _) = client.end()?;
        let Some(row) = rows.first() else {
            return Err(Bar::Closed(Error::Storage(
                "다른 프로그램이 PostgreSQL의 자료를 이어받았습니다.".to_string(),
            )));
        };
        let commits = number(cell(row, 0)?)?;
        self.owners = vec![owner];
        Ok(commits)
    }

    /// Whether the records are still ours, and nothing has changed them since `commits`.
    pub fn is_ours(&self, client: &mut Client, commits: i64) -> Result<(), Bar> {
        let rows = client.simple("select owner, commits from madang_meta.state")?;
        let row = rows.first().ok_or_else(odd)?;
        if number(cell(row, 0)?)? != self.owner() || number(cell(row, 1)?)? != commits {
            return Err(Bar::Closed(changed()));
        }
        Ok(())
    }
}

pub(super) fn changed() -> Error {
    Error::Storage("PostgreSQL의 자료가 이 프로그램 밖에서 바뀌었습니다.".to_string())
}

fn called(owner: i64) -> String {
    format!("madang {owner}")
}

/// What it says to have saved must be saved.
fn check(client: &mut Client) -> Result<(), Bar> {
    for name in ["fsync", "full_page_writes", "synchronous_commit"] {
        let rows = client.simple(&format!("show {name}"))?;
        if cell(rows.first().ok_or_else(odd)?, 0)? == "off" {
            return Err(Bar::Closed(Error::Storage(format!(
                "PostgreSQL의 {name}이(가) 꺼져 있습니다. 저장한 자료를 잃을 수 있어 시작하지 않습니다."
            ))));
        }
    }
    let rows = client.simple("select pg_is_in_recovery()")?;
    if cell(rows.first().ok_or_else(odd)?, 0)? != "f" {
        return Err(Bar::Away(Error::Storage(
            "이 PostgreSQL은 복제본이라 쓸 수 없습니다.".to_string(),
        )));
    }
    Ok(())
}

//! All records in PostgreSQL. The memory has a copy of them, from which everything is read.
//!
//! The hard part is a connection that breaks while a commit is on its way: then nobody knows whether it was written. The
//! program asks for it over a new connection, and stops working if it gets no answer.

mod hold;
mod load;
mod shape;
mod values;
mod views;

use super::raw::Raw;
use super::schema::{Schema, StoredModel};
use super::wal::{Change, Commit};
use crate::def::registry::{FieldNo, Registry};
use crate::store::{Rows, Store};
pub(crate) use hold::Which;
use hold::{Bar, Hold, changed};
use mbase::{Error, Res, platform};
use mpg::{Client, Place, Reply, Trouble};
use std::thread;
use std::time::Duration;
use values::{put_line, text_of};

/// How long the program tries to find out what has become of a commit.
const PATIENCE: i64 = 30_000;
/// A program that has just ended may still have the lock.
const START: i64 = 5_000;
/// Records in memory that were confirmed longer ago are confirmed before they are used.
const FRESH: i64 = 5_000;
/// Between two tries to connect, while nobody waits for a commit.
const PAUSE: i64 = 1_000;

pub(crate) struct Postgres {
    hold: Hold,
    /// `None` while the server is away.
    client: Option<Client>,
    /// As `put` and `cut` need them, by `ModelNo`.
    statements: Vec<(String, String)>,
    /// The number of the last transaction that is there.
    commits: i64,
    confirmed: i64,
    tried: i64,
    /// Whether the transaction of the start is still open.
    is_starting: bool,
}

/// What has become of a transaction.
pub(crate) enum Kept {
    Yes,
    /// It isn't there and never will be.
    No(Error),
    /// The records in memory can't be trusted any more.
    Unknown(Error),
}

impl Postgres {
    /// Gives the fields that have no values yet, too.
    pub fn open(
        place: Place,
        which: &Which,
        reg: &Registry,
    ) -> Res<(Postgres, Store, Vec<FieldNo>)> {
        let (mut postgres, raw) = Postgres::read(place, which)?;
        let before = raw.schema.clone();
        let (store, added) = raw.into_store(reg)?;
        postgres.suit(reg, &before, &store)?;
        Ok((postgres, store, added))
    }

    /// Takes over all records. Everything up to `started` is one transaction: if the program can't start, nothing has
    /// changed.
    pub(super) fn read(place: Place, which: &Which) -> Res<(Postgres, Raw)> {
        let mut hold = Hold::new(place);
        let end = platform::now_millis().saturating_add(START);
        let mut client = hold.connect(end).map_err(reason)?;
        client.simple("begin")?;
        let commits = hold.take(&mut client, which).map_err(reason)?;
        let raw = load::all(&mut client, commits)?;
        let postgres = Postgres {
            hold,
            client: Some(client),
            statements: Vec::new(),
            commits,
            confirmed: platform::now_millis(),
            tried: 0,
            is_starting: true,
        };
        Ok((postgres, raw))
    }

    /// Makes the records these, whatever they were. They are read again and compared before it counts.
    pub(super) fn fill(place: Place, which: &Which, raw: &Raw) -> Res<()> {
        let (mut postgres, old) = Postgres::read(place, which)?;
        let client = postgres.client.as_mut().ok_or_else(away)?;
        let next_ids: Vec<i64> = raw.tables.iter().map(|table| table.next_id).collect();
        let write = |client: &mut Client| -> Res<()> {
            for model in &old.schema.models {
                client.simple(&format!("truncate {}", shape::table(model)?))?;
            }
            shape::change(client, &old.schema, &raw.schema, &next_ids)?;
            for (model, table) in raw.schema.models.iter().zip(&raw.tables) {
                copy_in(client, model, &table.rows)?;
            }
            Ok(())
        };
        if old.schema == raw.schema {
            write(client)?;
        } else {
            // The next start makes the views again. It knows the models.
            views::around(client, &[], write)?;
        }
        // It never goes back, so that a number stands for one state only.
        let commits = old.commits.saturating_add(1).max(raw.commits);
        let sql = "update madang_meta.state set commits = $1::bigint";
        client.once(sql, &[Some(commits.to_string())])?;
        client.end()?;
        if let Some(what) = raw.difference(&load::all(client, commits)?) {
            return Err(Error::Storage(format!(
                "PostgreSQL에 넣은 자료가 처음과 다릅니다: {what}"
            )));
        }
        postgres.started()
    }

    /// Brings the tables in line with the models, before the first records are written.
    fn suit(&mut self, reg: &Registry, before: &Schema, store: &Store) -> Res<()> {
        let schema = Schema::of(reg)?;
        self.statements = statements(&schema)?;
        let client = self.client.as_mut().ok_or_else(away)?;
        let next_ids: Vec<i64> = store.tables.iter().map(|table| table.next_id).collect();
        views::around(client, &views::of(reg, &schema)?, |client| {
            if *before == schema {
                return Ok(());
            }
            shape::change(client, before, &schema, &next_ids)
        })?;
        prepare(client, &self.statements)?;
        Ok(())
    }

    pub fn started(&mut self) -> Res<()> {
        let client = self.client.as_mut().ok_or_else(away)?;
        client.once("commit", &[])?;
        let (_, tag) = client.end()?;
        // That is how it answers if something in the transaction has failed.
        if tag != "COMMIT" {
            return Err(Error::Storage(format!("PostgreSQL: {tag}")));
        }
        self.is_starting = false;
        self.confirmed = platform::now_millis();
        Ok(())
    }

    /// To be called before anything is read. The outer error is final.
    pub fn confirm(&mut self) -> Res<Res<()>> {
        let now = platform::now_millis();
        // A clock that was set back must not keep an old answer fresh.
        let age = now.checked_sub(self.confirmed).filter(|age| *age >= 0);
        if self.is_starting || (self.client.is_some() && age.is_some_and(|age| age < FRESH)) {
            return Ok(Ok(()));
        }
        if let Some(client) = &mut self.client {
            match self.hold.is_ours(client, self.commits) {
                Ok(()) => {
                    self.confirmed = now;
                    return Ok(Ok(()));
                }
                Err(Bar::Closed(error)) => return Err(error),
                Err(Bar::Away(error)) => self.lose(&error),
            }
        }
        let waited = now.checked_sub(self.tried).filter(|waited| *waited >= 0);
        if waited.is_some_and(|waited| waited < PAUSE) {
            return Ok(Err(away()));
        }
        let found = self.rejoin(now.saturating_add(PAUSE));
        self.tried = platform::now_millis();
        match found {
            Ok(commits) if commits == self.commits => Ok(Ok(())),
            Ok(_) => Err(changed()),
            Err(Bar::Closed(error)) => Err(error),
            Err(Bar::Away(error)) => Ok(Err(error)),
        }
    }

    pub fn append(&mut self, commit: &Commit) -> Kept {
        let Some(client) = &mut self.client else {
            return Kept::No(away());
        };
        let owner = self.hold.owner();
        let sent = send(client, commit, owner, self.is_starting);
        match sent {
            Ok(tag) if self.is_starting || tag == "COMMIT" => {
                self.commits = commit.seq;
                self.confirmed = platform::now_millis();
                Kept::Yes
            }
            Ok(tag) => Kept::Unknown(Error::Storage(format!("PostgreSQL: {tag}"))),
            Err(Trouble::Refused { code, .. }) if code == "MD001" => Kept::Unknown(changed()),
            // Then nothing of the start is left, and it can't go on.
            Err(refused) if self.is_starting => {
                self.client = None;
                Kept::No(Error::from(refused))
            }
            Err(refused @ Trouble::Refused { .. }) => {
                if let Err(error) = client.simple("rollback") {
                    self.lose(&Error::from(error));
                }
                Kept::No(Error::from(refused))
            }
            Err(lost) => {
                self.lose(&Error::from(lost));
                self.look_for(commit.seq)
            }
        }
    }

    pub fn compare(&mut self, reg: &Registry, store: &Store) -> Res<()> {
        let client = self.client.as_mut().ok_or_else(away)?;
        client.simple("begin isolation level repeatable read read only")?;
        let raw = load::all(client, self.commits);
        client.simple("rollback")?;
        let (there, _) = raw?.into_store(reg)?;
        let tables = store.tables.iter().zip(&there.tables);
        for (model, (here, there)) in reg.models.iter().zip(tables) {
            let what = if here.next_id == there.next_id {
                here.rows.difference(&there.rows)
            } else {
                Some("다음 번호".to_string())
            };
            if let Some(what) = what {
                let name = &model.name;
                return Err(Error::Storage(format!(
                    "PostgreSQL의 자료가 메모리와 다릅니다: {name} {what}"
                )));
            }
        }
        Ok(())
    }

    /// Finds out whether the last transaction was written.
    fn look_for(&mut self, seq: i64) -> Kept {
        let end = platform::now_millis().saturating_add(PATIENCE);
        loop {
            match self.rejoin(end) {
                Ok(commits) if commits == seq => {
                    self.commits = seq;
                    return Kept::Yes;
                }
                Ok(commits) if commits == self.commits => return Kept::No(away()),
                Ok(_) => return Kept::Unknown(changed()),
                Err(Bar::Closed(error)) => return Kept::Unknown(error),
                Err(Bar::Away(error)) if platform::now_millis() >= end => {
                    return Kept::Unknown(error);
                }
                Err(Bar::Away(_)) => thread::sleep(Duration::from_millis(200)),
            }
        }
    }

    fn rejoin(&mut self, end: i64) -> Result<i64, Bar> {
        let mut client = self.hold.connect(end)?;
        let commits = self.hold.retake(&mut client)?;
        prepare(&mut client, &self.statements)?;
        self.client = Some(client);
        self.confirmed = platform::now_millis();
        platform::log("info", "PostgreSQL is back");
        Ok(commits)
    }

    fn lose(&mut self, error: &Error) {
        platform::log("error", &error.to_string());
        self.client = None;
    }
}

fn copy_in(client: &mut Client, model: &StoredModel, rows: &Rows) -> Res<()> {
    let columns = shape::names(&shape::columns(model)?);
    let sql = format!("copy {} ({columns}) from stdin", shape::table(model)?);
    let mut rows = rows.iter();
    client.copy_in(&sql, |out| {
        if let Some((_, row)) = rows.next() {
            put_line(out, row);
        }
        Ok(())
    })?;
    Ok(())
}

fn reason(bar: Bar) -> Error {
    match bar {
        Bar::Away(error) | Bar::Closed(error) => error,
    }
}

fn away() -> Error {
    Error::Storage("PostgreSQL에 연결되어 있지 않습니다.".to_string())
}

/// For each model, how a record is written and how one is deleted.
fn statements(schema: &Schema) -> Res<Vec<(String, String)>> {
    let mut statements = Vec::new();
    for model in &schema.models {
        let (table, columns) = (shape::table(model)?, shape::columns(model)?);
        let mut values = Vec::new();
        let mut sets = Vec::new();
        for (number, (column, sort)) in columns.iter().enumerate() {
            values.push(format!("${}::{}", number.saturating_add(1), sort.cast()));
            sets.push(format!("{column} = excluded.{column}"));
        }
        let put = format!(
            "insert into {table} ({}) values ({}) on conflict (id) do update set {}",
            shape::names(&columns),
            values.join(", "),
            sets.join(", ")
        );
        statements.push((put, format!("delete from {table} where id = $1::bigint")));
    }
    Ok(statements)
}

fn prepare(client: &mut Client, statements: &[(String, String)]) -> Reply<()> {
    for (place, (put, cut)) in statements.iter().enumerate() {
        client.prepare(&format!("put{place}"), put)?;
        client.prepare(&format!("cut{place}"), cut)?;
    }
    for (name, sql) in [
        ("begin", "begin"),
        ("commit", "commit"),
        (
            "step",
            "select madang_meta.step($1::bigint, $2::bigint, $3::bigint)",
        ),
        (
            "next",
            "update madang_meta.models set next_id = $2::bigint where place = $1::int",
        ),
    ] {
        client.prepare(name, sql)?;
    }
    client.end().map(|_| ())
}

/// Gives what the server says to have done last.
fn send(client: &mut Client, commit: &Commit, owner: i64, is_open: bool) -> Reply<String> {
    if !is_open {
        client.run("begin", &[])?;
    }
    let before = commit.seq.saturating_sub(1);
    let step = [owner, before, commit.seq].map(|number| Some(number.to_string()));
    client.run("step", &step)?;
    for change in &commit.changes {
        match change {
            Change::Put { model, row, .. } => {
                let values: Vec<Option<String>> = row.cells().map(text_of).collect();
                client.run(&format!("put{}", model.0), &values)?;
            }
            Change::Remove { model, id } => {
                client.run(&format!("cut{}", model.0), &[Some(id.to_string())])?;
            }
            Change::Next { model, next_id } => {
                let values = [Some(model.0.to_string()), Some(next_id.to_string())];
                client.run("next", &values)?;
            }
        }
    }
    if !is_open {
        client.run("commit", &[])?;
    }
    client.end().map(|(_, tag)| tag)
}

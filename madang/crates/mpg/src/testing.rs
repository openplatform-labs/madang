//! For tests: a database of its own for each of them, on the server that `MADANG_TEST_POSTGRES` names.
//!
//! `tools/postgres-tests.sh` sets it. Without it no test talks to a PostgreSQL.

use crate::{Client, Place, Reply, Trouble};
use std::env;
use std::sync::atomic::{AtomicU64, Ordering};

const SERVER: &str = "MADANG_TEST_POSTGRES";
const PASSWORD_FILE: &str = "MADANG_TEST_POSTGRES_PASSWORD_FILE";

static COUNT: AtomicU64 = AtomicU64::new(0);

/// Whether the tests are to keep their records in PostgreSQL.
pub fn is_asked() -> bool {
    env::var(SERVER).is_ok()
}

/// An empty database. When nobody is connected to it any more, another test gets it.
pub struct Base {
    pub place: Place,
    /// For looking into it from outside. It has no lock.
    pub client: Client,
}

impl Base {
    pub fn new() -> Reply<Base> {
        let mut place = server()?;
        let mut client = Client::connect(&place)?;
        // One test at a time chooses, until it is connected.
        client.simple("select pg_advisory_lock(1)")?;
        // Making and above all dropping a database takes long, and holds up the whole server.
        let free = "select datname from pg_database as it where datname like 'madang_test_%' and not exists \
                    (select from pg_stat_activity where datname = it.datname) limit 1";
        let free = client
            .simple(free)?
            .pop()
            .and_then(|mut row| row.pop())
            .flatten();
        let name = match free {
            Some(name) => name,
            None => {
                let number = COUNT.fetch_add(1, Ordering::Relaxed);
                let name = format!("madang_test_{}_{number}", std::process::id());
                client.simple(&format!("create database {name}"))?;
                name
            }
        };
        place.database = name;
        let mut own = Client::connect(&place)?;
        own.simple("drop schema if exists madang_read, madang, madang_meta cascade")?;
        Ok(Base { place, client: own })
    }

    /// A second one with the same in it, as a backup that is put back at once. Nobody else may be connected to this one.
    pub fn twin(&mut self) -> Reply<Base> {
        let mut client = Client::connect(&server()?)?;
        client.simple("select pg_advisory_lock(1)")?;
        // Nothing is copied while somebody is connected, and that somebody would be this.
        self.client = Client::connect(&server()?)?;
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("madang_test_{}_{number}", std::process::id());
        let old = &self.place.database;
        client.simple(&format!(
            "select pg_terminate_backend(pid) from pg_stat_activity where datname = '{old}'"
        ))?;
        client.simple(&format!("create database {name} template {old}"))?;
        self.client = Client::connect(&self.place)?;
        let place = Place {
            database: name,
            ..self.place.clone()
        };
        let own = Client::connect(&place)?;
        Ok(Base { place, client: own })
    }
}

fn server() -> Reply<Place> {
    let named = |name: &str| {
        env::var(name)
            .map_err(|_| Trouble::Lost(format!("{name} isn't set, see postgres-tests.sh")))
    };
    let address = named(SERVER)?;
    let address = address
        .parse()
        .map_err(|_| Trouble::Lost(format!("{SERVER} is no address: {address}")))?;
    let password = std::fs::read_to_string(named(PASSWORD_FILE)?)?;
    Ok(Place {
        address,
        user: "madang".to_string(),
        database: "madang".to_string(),
        password: password.trim().to_string(),
        application: "test".to_string(),
        patience_secs: 30,
    })
}

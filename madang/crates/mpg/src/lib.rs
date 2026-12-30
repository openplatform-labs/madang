//! A client for PostgreSQL that speaks version 3 of its protocol over TCP. It logs in with SCRAM-SHA-256 only and has no TLS.

mod base64;
mod client;
mod login;
pub mod testing;
mod trouble;
mod wire;

pub use base64::{from_base64, to_base64};
pub use client::{Client, Rows};
pub use login::{Proof, prove};
pub use trouble::{Reply, Trouble};

use std::net::SocketAddr;

/// Where the server is. Without TLS only this computer will do, or the near end of a tunnel.
#[derive(Clone)]
pub struct Place {
    pub address: SocketAddr,
    pub user: String,
    pub database: String,
    pub password: String,
    /// How it shows up in `pg_stat_activity`.
    pub application: String,
    /// How long the server may be silent.
    pub patience_secs: u64,
}

//! Types and helpers that every Madang crate shares. See API.md.

pub mod crypto;
pub mod date;
pub mod datetime;
pub mod dec;
pub mod error;
pub mod json;
pub mod platform;
pub mod round;
pub mod text;

pub use date::Date;
pub use datetime::{DateTime, Zone};
pub use dec::Dec;
pub use error::{Error, Res};
pub use json::Json;
pub use platform::Clock;
pub use round::{Round, div_round};

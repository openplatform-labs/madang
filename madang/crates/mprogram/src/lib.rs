//! How modules become a program: its options, the first start, the two ports and what they answer. `madang` is one such
//! program. Another one names the modules that it wants, those of `standard` among them, and needs nothing else:
//!
//! ```no_run
//! use mprogram::{Program, standard};
//! use std::process::ExitCode;
//!
//! fn main() -> ExitCode {
//!     Program {
//!         name: "madang",
//!         modules: standard::MODULES.to_vec(),
//!         demo: standard::load_demo,
//!     }
//!     .main()
//! }
//! ```
//!
//! `extensions/README.md` says how to build such a program outside of this workspace. The other modules here are open for
//! the checks of `madang`. They may change with any version.

pub mod api;
pub mod commerce;
pub mod config;
pub mod connect;
pub mod first_start;
mod program;
pub mod serve;
pub mod standard;

pub use program::{Demo, Program};

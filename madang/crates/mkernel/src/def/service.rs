//! What a program outside asks a module, such as the one that keeps the heads of the evidence.

use crate::tx::Tx;
use mbase::{Json, Res};

/// Gets the company of the connection, what is asked (the rest of the path) and the body. It runs without access checks,
/// so it tells only what it was written to tell, and only of this company.
pub type ServiceFn = fn(&mut Tx, i64, &str, &Json) -> Res<Json>;

/// An administrator allows it to one connection of each company.
#[derive(Debug, Clone)]
pub struct Service {
    pub name: String,
    pub label: String,
    pub(crate) run: ServiceFn,
}

impl Service {
    pub fn new(name: &str, label: &str, run: ServiceFn) -> Service {
        Service {
            name: name.to_string(),
            label: label.to_string(),
            run,
        }
    }
}

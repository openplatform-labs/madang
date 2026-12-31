//! What a later module has people finish for a record of an earlier one, such as the tasks for a piece of the work. The
//! earlier module says what follows from it, and need not know who counts what.

use super::spec::BatchFn;

/// Two stored fields of the record, which the later module keeps right: how many are done, and how many there are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tally {
    pub done: String,
    pub all: String,
}

/// A model for which others may count.
#[derive(Debug, Clone)]
pub(crate) struct TallyPlace {
    /// Runs after one of the numbers has changed.
    pub follow: BatchFn,
    pub tallies: Vec<Tally>,
}

//! What a later module has people finish for a record of an earlier one, such as the tasks for a piece of the work. The
//! earlier module says what follows from it, and need not know who counts what.

use super::spec::BatchFn;

/// What is counted, and two stored fields of the record which the later module keeps right: how many are done, and how
/// many there are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tally {
    /// The records that are counted, and their link to the one that they are counted for.
    pub model: String,
    pub link: String,
    pub done: String,
    pub all: String,
}

/// A model for which others may count.
#[derive(Debug, Clone)]
pub(crate) struct TallyPlace {
    /// Runs after one of the numbers has changed.
    pub follow: BatchFn,
    /// Runs with the records that something is to be counted for, and refuses if the user has no part in one.
    pub admit: BatchFn,
    pub tallies: Vec<Tally>,
}

/// What has to be asked when a counted record gets its link, or another one.
#[derive(Debug, Clone)]
pub(crate) struct Joint {
    pub model: String,
    pub link: String,
    pub admit: BatchFn,
}

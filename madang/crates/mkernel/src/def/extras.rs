//! What a company adds to the documents of a model without a program. Both the definitions and the values are records
//! of the kernel, so nothing in the program depends on them: no rule, no sum and no script can name one.

/// A model that takes them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExtraPlace {
    pub model: String,
    /// The way from a document to its company. Each company has its own.
    pub company: String,
}

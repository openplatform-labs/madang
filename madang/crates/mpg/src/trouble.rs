use mbase::Error;
use std::fmt;
use std::io;

/// Whoever waits for a commit has to tell these apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// The server said no. Nothing of the transaction has happened.
    Refused { code: String, text: String },
    /// Nobody knows what the server has done of what was sent. The connection is of no use any more.
    Lost(String),
}

pub type Reply<T> = Result<T, Trouble>;

impl fmt::Display for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Trouble::Refused { code, text } => write!(f, "PostgreSQL refused ({code}): {text}"),
            Trouble::Lost(text) => write!(f, "PostgreSQL is lost: {text}"),
        }
    }
}

impl From<io::Error> for Trouble {
    fn from(error: io::Error) -> Trouble {
        Trouble::Lost(error.to_string())
    }
}

/// Something of our own. It comes up before a login is complete.
impl From<Error> for Trouble {
    fn from(error: Error) -> Trouble {
        Trouble::Lost(error.to_string())
    }
}

impl From<Trouble> for Error {
    fn from(trouble: Trouble) -> Error {
        Error::Storage(trouble.to_string())
    }
}

pub(crate) fn odd(what: &str) -> Trouble {
    Trouble::Lost(format!("an answer that makes no sense: {what}"))
}

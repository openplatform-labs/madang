use std::fmt;
use std::io;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Invalid(String),
    Access(String),
    NotFound(String),
    Conflict(String),
    Overflow,
    Storage(String),
    Bug(String),
}

pub type Res<T> = Result<T, Error>;

impl Error {
    /// What the user may read. `Storage` and `Bug` keep their detail for the server log.
    pub fn user_message(&self) -> String {
        match self {
            Error::Invalid(text)
            | Error::Access(text)
            | Error::NotFound(text)
            | Error::Conflict(text) => text.clone(),
            Error::Overflow => {
                "금액이나 수량이 너무 큽니다. 적은 수를 확인해 주십시오.".to_string()
            }
            Error::Storage(_) => {
                "저장소에 문제가 생겨 처리하지 못했습니다. 관리자에게 문의하십시오.".to_string()
            }
            Error::Bug(_) => {
                "내부 오류로 처리하지 못했습니다. 관리자에게 문의하십시오.".to_string()
            }
        }
    }
}

/// The full detail, for logs.
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Invalid(text) => write!(f, "invalid: {text}"),
            Error::Access(text) => write!(f, "access: {text}"),
            Error::NotFound(text) => write!(f, "not found: {text}"),
            Error::Conflict(text) => write!(f, "conflict: {text}"),
            Error::Overflow => write!(f, "overflow"),
            Error::Storage(text) => write!(f, "storage: {text}"),
            Error::Bug(text) => write!(f, "bug: {text}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Error {
        Error::Storage(error.to_string())
    }
}

use std::fmt;
use ordered_id as id;
use storage_types as storage;

#[derive(Debug)]
pub enum Error {
    Id(id::Error),
    Storage(storage::Error),
    Json(serde_json::Error),
    NoProjectContext,
    Runtime(anyhow::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Id(e) => write!(f, "{}", e),
            Error::Storage(e) => write!(f, "{}", e),
            Error::Json(e) => write!(f, "{}", e),
            Error::NoProjectContext => write!(f, "no active project context"),
            Error::Runtime(e) => write!(f, "{}", e),
        }
    }
}

impl std::error::Error for Error {}

impl From<id::Error> for Error {
    fn from(value: id::Error) -> Self {
        Error::Id(value)
    }
}

impl From<storage::Error> for Error {
    fn from(value: storage::Error) -> Self {
        Error::Storage(value)
    }
}

impl From<serde_json::Error> for Error {
    fn from(value: serde_json::Error) -> Self {
        Error::Json(value)
    }
}

impl From<anyhow::Error> for Error {
    fn from(value: anyhow::Error) -> Self {
        Error::Runtime(value)
    }
}

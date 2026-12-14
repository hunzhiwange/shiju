use serde::{Deserialize, Serialize};

#[derive(Debug)]
pub enum Error {
    NotGit(String),

    MissingProject(String),

    Invalid(String),

    Io(std::io::Error),

    #[cfg(not(target_arch = "wasm32"))]
    Join(tokio::task::JoinError),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NotGit(e) => write!(f, "{}", e),
            Error::MissingProject(e) => write!(f, "{}", e),
            Error::Invalid(e) => write!(f, "{}", e),
            Error::Io(e) => write!(f, "{}", e),
            #[cfg(not(target_arch = "wasm32"))]
            Error::Join(e) => write!(f, "{}", e),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(value: std::io::Error) -> Self {
        Error::Io(value)
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl From<tokio::task::JoinError> for Error {
    fn from(value: tokio::task::JoinError) -> Self {
        Error::Join(value)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Info {
    pub name: String,

    pub branch: String,

    pub directory: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CreateInput {
    pub name: Option<String>,

    #[serde(rename = "startCommand")]
    pub start_command: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoveInput {
    pub directory: String,

    #[serde(default)]
    pub force: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResetInput {
    pub directory: String,

    #[serde(rename = "baseRef")]
    pub base_ref: Option<String>,
}

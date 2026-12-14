use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Added,
    Deleted,
    Modified,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Info {
    pub path: String,
    pub added: i64,
    pub removed: i64,
    pub status: Status,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeType {
    File,
    Directory,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Node {
    pub name: String,
    pub path: String,
    pub absolute: String,
    pub r#type: NodeType,
    pub ignored: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContentType {
    Text,
    Binary,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Content {
    pub r#type: ContentType,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diff: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub encoding: Option<String>,
    #[serde(rename = "mimeType", skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
}

#[derive(Debug)]
pub enum Error {
    AccessDenied(String),
    Io(std::io::Error),
    BinaryFile(String),
    InvalidText(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AccessDenied(path) => {
                write!(f, "Access denied: path escapes project directory: {}", path)
            }
            Self::Io(err) => write!(f, "{}", err),
            Self::BinaryFile(path) => write!(f, "Binary file cannot be read as text: {path}"),
            Self::InvalidText(path) => write!(f, "Invalid or unsupported text encoding: {path}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

#[derive(Debug, Clone)]
pub struct SearchInput {
    pub query: String,
    pub limit: usize,
    pub dirs: bool,
    pub r#type: Option<String>,
}

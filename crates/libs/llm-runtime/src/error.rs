use message_types as message;
#[derive(Debug)]
pub enum Error {
    ProviderNotFound(String),
    Http(reqwest::Error),
    Aborted,
    Api(message::AssistantError),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::ProviderNotFound(id) => write!(f, "provider not found: {}", id),
            Error::Http(e) => write!(f, "{}", e),
            Error::Aborted => write!(f, "aborted"),
            Error::Api(message::AssistantError::Unknown { message }) => {
                write!(f, "{}", message.strip_prefix("acp: ").unwrap_or(message))
            }
            Error::Api(e) => {
                write!(f, "{}", serde_json::to_string(e).unwrap_or_else(|_| "?".to_string()))
            }
        }
    }
}

impl std::error::Error for Error {}

impl From<reqwest::Error> for Error {
    fn from(value: reqwest::Error) -> Self {
        Error::Http(value)
    }
}

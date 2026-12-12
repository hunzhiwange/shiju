use serde::{Deserialize, Serialize};

pub const OAUTH_DUMMY_KEY: &str = "vibewindow-oauth-dummy-key";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiInfo {
    pub key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Info {
    Api(ApiInfo),
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

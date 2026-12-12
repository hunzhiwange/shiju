use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Deserialize)]
pub(crate) struct ComputerUseResponse {
    #[serde(default)]
    pub(crate) success: Option<bool>,

    #[serde(default)]
    pub(crate) data: Option<Value>,

    #[serde(default)]
    pub(crate) error: Option<String>,
}
#[cfg(test)]
#[path = "response_tests.rs"]
mod response_tests;

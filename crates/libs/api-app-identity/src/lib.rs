use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomIconEntry {
    pub id: String,
    pub name: String,
    pub data: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddCustomIconRequest {
    pub name: String,
    pub data: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddCustomIconResult {
    pub icon: CustomIconEntry,
    pub existed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameCustomIconRequest {
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentAppsErrorCode {
    InvalidInput,
    NotFound,
    Conflict,
    StorageUnavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentAppsErrorResponse {
    pub code: AgentAppsErrorCode,
    pub message: String,
}

pub mod catalog;
pub use catalog::*;
#[cfg(test)]
mod catalog_tests;
pub mod installations;
pub use installations::*;
#[cfg(test)]
mod installations_tests;
pub mod launch;
pub use launch::*;
#[cfg(test)]
mod launch_tests;
pub mod preferences;
pub use preferences::*;
#[cfg(test)]
mod preferences_tests;
pub mod read;
pub use read::*;
#[cfg(test)]
mod icon_tests;

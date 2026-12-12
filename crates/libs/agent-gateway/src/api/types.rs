use serde::Serialize;

pub use gateway_memory::{MemoryQuery, MemoryStoreBody};

pub use gateway_cron::requests::{CronAddBody, CronUpdateBody};

pub use gateway_integrations::IntegrationCredentialsUpdateBody;
#[derive(Debug, Clone, Serialize)]
pub struct IntegrationCredentialsField {
    pub key: String,

    pub label: String,

    pub required: bool,

    pub has_value: bool,

    pub input_type: &'static str,

    #[serde(default)]
    pub options: Vec<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_value: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub masked_value: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct IntegrationSettingsEntry {
    pub id: String,

    pub name: String,

    pub description: String,

    pub category: agent_integrations::IntegrationCategory,

    pub status: agent_integrations::IntegrationStatus,

    pub configured: bool,

    pub activates_default_provider: bool,

    pub fields: Vec<IntegrationCredentialsField>,
}

#[derive(Debug, Clone, Serialize)]
pub struct IntegrationSettingsPayload {
    pub revision: String,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_default_provider_integration_id: Option<String>,

    pub integrations: Vec<IntegrationSettingsEntry>,
}

#[cfg(test)]
#[path = "types_tests.rs"]
mod types_tests;

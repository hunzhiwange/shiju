pub use model_reasoning::ReasoningOption;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiInfo {
    pub id: String,
    pub url: String,
    #[serde(default = "default_adapter")]
    pub adapter: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "model_protocols::deserialize_protocols"
    )]
    pub protocols: Option<Vec<model_protocols::ProtocolEndpoint>>,
}

pub fn default_adapter() -> String {
    "openai-compatible".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityIO {
    pub text: bool,
    pub audio: bool,
    pub image: bool,
    pub video: bool,
    pub pdf: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum InterleavedCapability {
    Bool(bool),
    Field { field: String },
}

#[derive(Debug, Clone)]
pub struct CatalogExecutionCapabilities {
    pub input: Option<CapabilityIO>,
    pub tool_calls_unsupported: bool,
    pub connection: Option<ModelConnectionRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelConnectionRef {
    pub id: String,
    pub revision: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Capabilities {
    pub temperature: bool,
    pub reasoning: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_options: Option<Vec<ReasoningOption>>,
    pub attachment: bool,
    pub toolcall: bool,
    #[serde(default)]
    pub native_tool_search: bool,
    #[serde(skip)]
    pub catalog_execution: Option<CatalogExecutionCapabilities>,
    pub input: CapabilityIO,
    pub output: CapabilityIO,
    pub interleaved: InterleavedCapability,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelCostCache {
    pub read: f64,
    pub write: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelCostOver200k {
    pub input: f64,
    pub output: f64,
    pub cache: ModelCostCache,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelCost {
    pub input: f64,
    pub output: f64,
    pub cache: ModelCostCache,
    #[serde(default)]
    pub experimental_over_200k: Option<ModelCostOver200k>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelLimit {
    pub context: u64,
    #[serde(default)]
    pub input: Option<u64>,
    pub output: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Model {
    pub id: String,
    #[serde(rename = "providerID")]
    pub provider_id: String,
    pub api: ApiInfo,
    pub name: String,
    #[serde(default)]
    pub family: Option<String>,
    pub capabilities: Capabilities,
    pub cost: ModelCost,
    pub limit: ModelLimit,
    pub status: String,
    #[serde(default)]
    pub options: HashMap<String, Value>,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    pub release_date: String,
    #[serde(default)]
    pub variants: HashMap<String, HashMap<String, Value>>,
}

impl Model {
    pub fn connection(&self) -> Option<&ModelConnectionRef> {
        self.capabilities.catalog_execution.as_ref()?.connection.as_ref()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderSource {
    Env,
    Config,
    Custom,
    Api,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Info {
    pub id: String,
    pub name: String,
    pub source: ProviderSource,
    pub env: Vec<String>,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub options: HashMap<String, Value>,
    pub models: HashMap<String, Model>,
}

#[derive(Debug, Clone)]
pub struct ParsedModelRef {
    pub provider_id: String,
    pub model_id: String,
}

#[derive(Debug)]
pub struct ModelNotFoundError {
    pub provider_id: String,
    pub model_id: String,
    pub suggestions: Vec<String>,
}

impl std::fmt::Display for ModelNotFoundError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.suggestions.is_empty() {
            write!(f, "未找到模型：{}/{}", self.provider_id, self.model_id)
        } else {
            write!(
                f,
                "未找到模型：{}/{}，你是不是想找：{}",
                self.provider_id,
                self.model_id,
                self.suggestions.join(", ")
            )
        }
    }
}

impl std::error::Error for ModelNotFoundError {}

pub fn uses_default_model(model: Option<&str>) -> bool {
    model.map(str::trim).is_none_or(|model| model.is_empty())
}

pub fn parse_model(s: &str) -> ParsedModelRef {
    let mut iter = s.split('/');
    let provider_id = iter.next().unwrap_or_default().to_string();
    let rest = iter.collect::<Vec<_>>().join("/");
    ParsedModelRef { provider_id, model_id: rest }
}

pub fn sort(mut models: Vec<Model>) -> Vec<Model> {
    let priority = ["gpt-5", "claude-sonnet-4", "big-pickle", "gemini-3-pro"];

    models.sort_by(|a, b| {
        let ai = priority.iter().position(|p| a.id.contains(p)).unwrap_or(usize::MAX);
        let bi = priority.iter().position(|p| b.id.contains(p)).unwrap_or(usize::MAX);

        ai.cmp(&bi)
            .then_with(|| {
                let al = if a.id.contains("latest") { 0 } else { 1 };
                let bl = if b.id.contains("latest") { 0 } else { 1 };
                al.cmp(&bl)
            })
            .then_with(|| b.id.cmp(&a.id))
    });

    models
}

#[cfg(test)]
#[path = "types_tests.rs"]
mod types_tests;

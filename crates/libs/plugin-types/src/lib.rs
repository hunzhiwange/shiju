use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PluginIdentity {
    name: String,
    marketplace: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginInstallMetadata {
    pub identity: PluginIdentity,
    pub source: String,
    pub version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginPath {
    pub raw: String,
    pub canonical_path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginManifest {
    pub root: PathBuf,
    pub manifest_path: PathBuf,
    pub name: String,
    pub version: Option<String>,
    pub description: Option<String>,
    pub author: Option<PluginAuthor>,
    pub homepage: Option<String>,
    pub repository: Option<String>,
    pub license: Option<String>,
    pub keywords: Vec<String>,
    pub skills: Vec<PluginPath>,
    pub mcp_servers: Option<PluginMcpServers>,
    pub hooks: Vec<PluginHookSource>,
    pub apps: Option<PluginPath>,
    pub onboarding_skill: Option<PluginPath>,
    pub interface: Option<PluginInterface>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PluginMcpServers {
    Path(PluginPath),
    Inline(serde_json::Map<String, serde_json::Value>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PluginHookSource {
    Path(PluginPath),
    Inline(serde_json::Map<String, serde_json::Value>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PluginAuthor {
    Name(String),
    Details(PluginAuthorDetails),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginAuthorDetails {
    pub name: String,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginInterface {
    pub display_name: Option<String>,
    pub short_description: Option<String>,
    pub long_description: Option<String>,
    pub developer_name: Option<String>,
    pub category: Option<String>,
    pub capabilities: Vec<String>,
    pub website_url: Option<String>,
    pub privacy_policy_url: Option<String>,
    pub terms_of_service_url: Option<String>,
    pub default_prompt: Vec<String>,
    pub brand_color: Option<String>,
    pub composer_icon: Option<PluginPath>,
    pub logo: Option<PluginPath>,
    pub logo_dark: Option<PluginPath>,
    pub screenshots: Vec<PluginPath>,
}

mod identity;

pub mod hook_manifest;
pub mod hooks;
pub mod path_audit;
pub use hook_manifest::{CodexHookDiagnostic, CodexHookEvent, CodexHookHandler, CodexHookMatcherGroup, CodexHooksManifest};
pub use hooks::{PluginHook, PluginHookEvent, PluginHookMode};

#[derive(Debug, Clone, PartialEq)]
pub struct PluginInstallResult {
    pub installed_dir: PathBuf,
    pub manifest: PluginManifest,
    pub identity: PluginIdentity,
}

#[derive(Debug)]
pub struct NpmPluginArchive {
    pub package: String,
    pub version: String,
    pub registry: String,
    pub sha256: String,
    pub bytes: Vec<u8>,
}

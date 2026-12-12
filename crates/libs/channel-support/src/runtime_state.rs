use std::{sync::{Arc, Mutex}, collections::HashMap, path::PathBuf};
use crate::{scope::{ChannelProjectState, ChannelMessageSnapshot}, routing::ChannelRouteSelection};
use channel_types::Channel;
use model_types::{Provider, ChatMessage};
use agent_memory::Memory;
use agent_observability::Observer;
use tool_types::Tool;
use agent_approval::ApprovalManager;
pub type RouteSelectionMap = Arc<Mutex<HashMap<String, ChannelRouteSelection>>>;

pub type ProviderCacheMap = Arc<Mutex<HashMap<String, Arc<dyn Provider>>>>;

pub type ConversationHistoryMap = Arc<Mutex<HashMap<String, Vec<ChatMessage>>>>;

#[derive(Clone)]
pub struct ChannelRuntimeContext {
    pub project_state: Arc<Mutex<ChannelProjectState>>,
    pub message_snapshot: Option<ChannelMessageSnapshot>,
    pub session_full_access: bool,
    pub channels_by_name: Arc<HashMap<String, Arc<dyn Channel>>>,
    pub provider: Arc<dyn Provider>,
    pub default_provider: Arc<String>,
    pub memory: Arc<dyn Memory>,
    pub tools_registry: Arc<Vec<Box<dyn Tool>>>,
    pub observer: Arc<dyn Observer>,
    pub system_prompt: Arc<String>,
    pub model: Arc<String>,
    pub temperature: f64,
    pub auto_save_memory: bool,
    pub max_iterations: usize,
    pub min_relevance_score: f64,
    pub conversation_histories: ConversationHistoryMap,
    pub provider_cache: ProviderCacheMap,
    pub route_overrides: RouteSelectionMap,
    pub api_key: Option<String>,
    pub api_url: Option<String>,
    pub reliability: Arc<agent_config::runtime_schema::ReliabilityConfig>,
    pub provider_runtime_options: agent_providers::ProviderRuntimeOptions,
    pub workspace_dir: Arc<PathBuf>,
    pub message_timeout_secs: u64,
    pub multimodal: agent_config::runtime_schema::MultimodalConfig,
    pub hooks: Option<Arc<agent_hooks::HookRunner>>,
    pub query_classification: agent_config::runtime_schema::QueryClassificationConfig,
    pub model_routes: Vec<agent_config::runtime_schema::ModelRouteConfig>,
    pub approval_manager: Arc<ApprovalManager>,
}

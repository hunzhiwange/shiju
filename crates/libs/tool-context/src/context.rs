use crate::read_state::{FileReadStateCache, FileReadStateEntry, FileSnapshot};
use crate::host::ContextHost;
use model_types::ChatMessage;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc::Sender;
use tokio_util::sync::CancellationToken;
use config_agent::DelegateCapabilityPolicy;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorktreeBindingState {
    pub directory: Option<String>,
    pub name: Option<String>,
    pub branch: Option<String>,
    pub entered_at_ms: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorkflowState {
    pub worktree: WorktreeBindingState,
    #[cfg(not(target_arch = "wasm32"))]
    #[serde(skip)]
    worktree_use: Option<Arc<std::fs::File>>,
}

pub use crate::{MAX_PENDING_IMAGE_RELOADS, PendingImageReloadQueue};

#[derive(Clone)]
enum ChatKnowledge {
    Gateway(Arc<BTreeSet<String>>),
    Turn(Arc<[String]>),
}

pub struct ToolUseContext<H: ContextHost> {
    #[cfg(not(target_arch = "wasm32"))]
    run_worktree_owner: Option<crate::run_worktree::RunWorktreeOwner>,
    session: String,
    task_reply: bool,
    session_skills: H::SessionSkillSources,
    tenant_scope: vw_api_transport::TenantScope,
    chat_knowledge: Option<ChatKnowledge>,
    #[cfg(not(target_arch = "wasm32"))]
    media_authority: Option<([u8; 32], tokio::runtime::Handle)>,
    media_model_selection: Option<vw_api_media::MediaModelSelection>,
    media_image_sources: Arc<[String]>,
    hook_input: Option<serde_json::Value>,
    hook_contexts: Arc<Mutex<Vec<String>>>,
    pub async_hooks: Arc<H::AsyncHooks>,
    agent_name: Option<String>,
    root: Option<String>,
    message_id: Option<String>,
    tool_call_id: Option<String>,
    full_access_enabled: bool,
    security: Option<Arc<H::SecurityPolicy>>,
    delegated_security: Option<Arc<H::SecurityPolicy>>,
    delegated_tools: Option<Arc<BTreeSet<String>>>,
    delegated_skill_rules: Vec<permission_types::Ruleset>,
    approval: Option<Arc<H::ApprovalManager>>,
    messages_view: Option<Arc<Vec<ChatMessage>>>,
    explicitly_requested_skills: Arc<BTreeSet<String>>,
    trusted_user_selected_skills: Arc<BTreeSet<String>>,
    native_mcp_selection: Option<Arc<BTreeSet<String>>>,
    native_permissions: Vec<Arc<H::EffectiveDefaults>>,
    delegate_skill_policy: Option<DelegateCapabilityPolicy>,
    delegate_default_allowed_skills: Arc<BTreeSet<String>>,
    read_state: Arc<Mutex<FileReadStateCache>>,
    observer: Option<Arc<H::Observer>>,
    progress_tx: Option<Sender<String>>,
    abort_token: Option<CancellationToken>,
    hook_runner: Option<Arc<H::HookRunner>>,
    plugin_snapshot: Option<Arc<H::PluginSessionSnapshot>>,
    non_cli_approval_context: Option<crate::approval::NonCliApprovalContext>,
    channel: Option<String>,
    provider: Option<String>,
    model: Option<String>,
    turn_id: Option<String>,
    iteration: usize,
    bypass_non_cli_approval_for_turn: bool,
    workflow: Arc<Mutex<WorkflowState>>,
    pending_image_reloads: Arc<Mutex<PendingImageReloadQueue>>,
    tool_discovery: Option<Arc<H::ToolDiscoverySession>>,
    tool_exposure_snapshot: Option<Arc<BTreeSet<String>>>,
    tool_catalog: Option<Arc<H::ToolCatalogSnapshot>>,
    live_tool_catalog: Option<Arc<H::ToolCatalog>>,
    invoked_skills: Arc<Mutex<Vec<H::InvokedSkillRecord>>>,
}
impl<H: ContextHost> Clone for ToolUseContext<H> {
    fn clone(&self) -> Self {
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            run_worktree_owner: self.run_worktree_owner.clone(),
            session: self.session.clone(),
            task_reply: self.task_reply,
            session_skills: self.session_skills.clone(),
            tenant_scope: self.tenant_scope.clone(),
            chat_knowledge: self.chat_knowledge.clone(),
            #[cfg(not(target_arch = "wasm32"))]
            media_authority: self.media_authority.clone(),
            media_model_selection: self.media_model_selection.clone(),
            media_image_sources: Arc::clone(&self.media_image_sources),
            hook_input: self.hook_input.clone(),
            hook_contexts: self.hook_contexts.clone(),
            async_hooks: self.async_hooks.clone(),
            agent_name: self.agent_name.clone(),
            root: self.root.clone(),
            message_id: self.message_id.clone(),
            tool_call_id: self.tool_call_id.clone(),
            full_access_enabled: self.full_access_enabled,
            security: self.security.clone(),
            delegated_security: self.delegated_security.clone(),
            delegated_tools: self.delegated_tools.clone(),
            delegated_skill_rules: self.delegated_skill_rules.clone(),
            approval: self.approval.clone(),
            messages_view: self.messages_view.clone(),
            explicitly_requested_skills: self.explicitly_requested_skills.clone(),
            trusted_user_selected_skills: self.trusted_user_selected_skills.clone(),
            native_mcp_selection: self.native_mcp_selection.clone(),
            native_permissions: self.native_permissions.clone(),
            delegate_skill_policy: self.delegate_skill_policy,
            delegate_default_allowed_skills: self.delegate_default_allowed_skills.clone(),
            read_state: self.read_state.clone(),
            observer: self.observer.clone(),
            progress_tx: self.progress_tx.clone(),
            abort_token: self.abort_token.clone(),
            hook_runner: self.hook_runner.clone(),
            plugin_snapshot: self.plugin_snapshot.clone(),
            non_cli_approval_context: self.non_cli_approval_context.clone(),
            channel: self.channel.clone(),
            provider: self.provider.clone(),
            model: self.model.clone(),
            turn_id: self.turn_id.clone(),
            iteration: self.iteration,
            bypass_non_cli_approval_for_turn: self.bypass_non_cli_approval_for_turn,
            workflow: self.workflow.clone(),
            pending_image_reloads: self.pending_image_reloads.clone(),
            tool_discovery: self.tool_discovery.clone(),
            tool_exposure_snapshot: self.tool_exposure_snapshot.clone(),
            tool_catalog: self.tool_catalog.clone(),
            live_tool_catalog: self.live_tool_catalog.clone(),
            invoked_skills: self.invoked_skills.clone(),
        }
    }
}


impl<H: ContextHost> Default for ToolUseContext<H> {
    fn default() -> Self {
        Self::new(
            "default",
            std::env::current_dir().ok().map(|path| path.to_string_lossy().to_string()),
        )
    }
}

impl<H: ContextHost> fmt::Debug for ToolUseContext<H> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ToolUseContext")
            .field("session", &self.session)
            .field("root", &self.root)
            .field("message_id", &self.message_id)
            .field("tool_call_id", &self.tool_call_id)
            .field("full_access_enabled", &self.full_access_enabled)
            .field("channel", &self.channel)
            .field("provider", &self.provider)
            .field("model", &self.model)
            .field("turn_id", &self.turn_id)
            .field("iteration", &self.iteration)
            .field("has_security", &self.security.is_some())
            .field("has_approval", &self.approval.is_some())
            .field("has_messages_view", &self.messages_view.is_some())
            .field("has_observer", &self.observer.is_some())
            .field("has_progress_tx", &self.progress_tx.is_some())
            .field("has_abort_token", &self.abort_token.is_some())
            .field("has_hook_runner", &self.hook_runner.is_some())
            .field("has_plugin_snapshot", &self.plugin_snapshot.is_some())
            .field("has_non_cli_approval_context", &self.non_cli_approval_context.is_some())
            .finish()
    }
}

impl<H: ContextHost> ToolUseContext<H> {
    pub fn with_session_skills(
        mut self,
        sources: H::SessionSkillSources,
    ) -> Self {
        self.session_skills = sources;
        self
    }
    pub fn session_skills(&self) -> &H::SessionSkillSources {
        &self.session_skills
    }

    pub fn record_invoked_skill(&self, record: H::InvokedSkillRecord) {
        self.invoked_skills.lock().unwrap_or_else(|error| error.into_inner()).push(record);
    }

    pub fn take_invoked_skills(&self) -> Vec<H::InvokedSkillRecord> {
        std::mem::take(&mut *self.invoked_skills.lock().unwrap_or_else(|error| error.into_inner()))
    }

    pub fn new(session: impl Into<String>, root: Option<String>) -> Self {
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            run_worktree_owner: None,
            session: session.into(),
            task_reply: false,
            tenant_scope: H::current_tenant_scope(),
            chat_knowledge: None,
            #[cfg(not(target_arch = "wasm32"))]
            media_authority: None,
            media_model_selection: None,
            media_image_sources: Arc::default(),
            hook_input: None,
            hook_contexts: Arc::new(Mutex::new(Vec::new())),
            async_hooks: Arc::default(),
            agent_name: None,
            root,
            message_id: None,
            tool_call_id: None,
            full_access_enabled: false,
            security: None,
            delegated_security: None,
            delegated_tools: None,
            delegated_skill_rules: Vec::new(),
            approval: None,
            messages_view: None,
            explicitly_requested_skills: Arc::new(BTreeSet::new()),
            trusted_user_selected_skills: Arc::new(BTreeSet::new()),
            native_mcp_selection: None,
            native_permissions: Vec::new(),
            delegate_skill_policy: None,
            delegate_default_allowed_skills: Arc::new(BTreeSet::new()),
            read_state: Arc::new(Mutex::new(FileReadStateCache::default())),
            observer: None,
            progress_tx: None,
            abort_token: None,
            hook_runner: None,
            plugin_snapshot: None,
            non_cli_approval_context: None,
            channel: None,
            provider: None,
            model: None,
            turn_id: None,
            iteration: 0,
            bypass_non_cli_approval_for_turn: false,
            workflow: Arc::new(Mutex::new(WorkflowState::default())),
            pending_image_reloads: Arc::new(Mutex::new(PendingImageReloadQueue::default())),
            tool_discovery: None,
            tool_exposure_snapshot: None,
            tool_catalog: None,
            live_tool_catalog: None,
            session_skills: Default::default(),
            invoked_skills: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn with_hook_input(mut self, input: serde_json::Value) -> Self {
        self.hook_input = Some(input);
        self
    }

    pub fn hook_input(&self) -> Option<&serde_json::Value> {
        self.hook_input.as_ref()
    }

    pub fn push_hook_context(&self, text: String) -> anyhow::Result<()> {
        let mut pending =
            self.hook_contexts.lock().map_err(|_| anyhow::anyhow!("hook context lock poisoned"))?;
        anyhow::ensure!(pending.len() < 64, "too many pending hook contexts");
        pending.push(text);
        Ok(())
    }

    pub fn take_hook_contexts(&self) -> Vec<String> {
        self.hook_contexts
            .lock()
            .map(|mut pending| std::mem::take(&mut *pending))
            .unwrap_or_default()
    }

    pub fn for_child(mut self, session: String, tools: Vec<String>) -> Self {
        if session != self.session {
            self.plugin_snapshot = None;
            self.media_model_selection = None;
            self.media_image_sources = Arc::default();
            self.task_reply = false;
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.media_authority = None;
            }
        }
        self.session = session.clone();
        self.delegated_tools = Some(Arc::new(tools.into_iter().collect()));
        self.chat_knowledge = None;
        self.agent_name = None;
        self.delegated_security = self.security.clone().or(self.delegated_security.clone());
        self.messages_view = None;
        self.with_turn_id(session)
    }

    pub fn inherit_delegated_authority(mut self) -> Self {
        if let Some(parent) = current_tool_use_context::<H>()
            && parent.session() == self.session()
            && parent.tenant_scope == self.tenant_scope
        {
            // A running tool cannot seed a second turn, even in the same session.
            if let Some(ChatKnowledge::Gateway(scope)) = &parent.chat_knowledge {
                self.chat_knowledge = Some(ChatKnowledge::Gateway(scope.clone()));
            }
            self.delegated_security = parent.delegated_security.clone();
            self.delegated_tools = parent.delegated_tools.clone();
            self.delegated_skill_rules = parent.delegated_skill_rules.clone();
            self.native_mcp_selection = parent.native_mcp_selection.clone();
            self.native_permissions = parent.native_permissions.clone();
            self.task_reply = parent.task_reply;
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.run_worktree_owner = parent.run_worktree_owner.clone();
                self.media_authority = parent.media_authority.clone();
            }
            self.workflow = parent.workflow.clone();
        }
        self
    }

    pub fn native_mcp_selection(&self) -> Option<&BTreeSet<String>> {
        self.native_mcp_selection.as_deref()
    }

    pub fn with_native_mcp_selection(mut self, mut ids: BTreeSet<String>) -> Self {
        if let Some(parent) = &self.native_mcp_selection {
            ids.retain(|id| parent.contains(id));
        }
        self.native_mcp_selection = Some(Arc::new(ids));
        self
    }

    pub fn with_native_permission(
        mut self,
        policy: Arc<H::EffectiveDefaults>,
    ) -> Self {
        self.native_permissions.push(policy);
        self
    }

    pub fn native_permission_action(
        &self,
        permission: &str,
        aliases: &[String],
        pattern: &str,
    ) -> permission_types::Action {
        use permission_types::Action;
        self.native_permissions.iter().fold(Action::Allow, |current, policy| {
            match (current, H::permission_action(policy, permission, aliases, pattern)) {
                (Action::Deny, _) | (_, Action::Deny) => Action::Deny,
                (Action::Ask, _) | (_, Action::Ask) => Action::Ask,
                _ => Action::Allow,
            }
        })
    }

    pub fn delegated_tool_is_allowed(&self, id: &str) -> bool {
        self.delegated_tools.as_ref().is_none_or(|tools| tools.contains(id))
    }

    pub fn is_delegated(&self) -> bool {
        self.delegated_tools.is_some()
    }

    pub fn with_delegated_skill_rules(
        mut self,
        rules: permission_types::Ruleset,
    ) -> Self {
        self.delegated_skill_rules.push(rules);
        self
    }

    pub fn delegated_skill_rules(&self) -> &[permission_types::Ruleset] {
        &self.delegated_skill_rules
    }

    pub fn delegated_security(&self) -> Option<&H::SecurityPolicy> {
        self.delegated_security.as_deref()
    }

    /// Only the gateway chat entry point establishes the selection ceiling.
    pub fn with_chat_knowledge_scope(mut self, ids: Vec<String>) -> Self {
        self.chat_knowledge = Some(ChatKnowledge::Gateway(Arc::new(ids.into_iter().collect())));
        self
    }

    pub fn admit_knowledge_selection(mut self, selection: Option<Vec<String>>) -> Self {
        if let (Some(ChatKnowledge::Gateway(scope)), Some(mut ids)) =
            (self.chat_knowledge.take(), selection)
            && !self.is_delegated()
            && !self.is_task_reply()
        {
            ids.retain(|id| scope.contains(id));
            self.chat_knowledge = Some(ChatKnowledge::Turn(ids.into()));
        }
        self
    }

    /// None disables knowledge tools. An empty slice permits no document reads.
    pub fn knowledge_dataset_ids(&self) -> Option<&[String]> {
        match &self.chat_knowledge {
            Some(ChatKnowledge::Turn(ids)) => Some(ids),
            _ => None,
        }
    }

    pub fn tenant_scope(&self) -> vw_api_transport::TenantScope {
        self.tenant_scope.clone()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn with_media_authority(
        mut self,
        authority: Option<([u8; 32], tokio::runtime::Handle)>,
    ) -> Self {
        self.media_authority = authority;
        self
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn media_authority(&self) -> Option<&([u8; 32], tokio::runtime::Handle)> {
        self.media_authority.as_ref()
    }

    pub fn with_media_model_selection(mut self, selection: vw_api_media::MediaModelSelection) -> Self {
        self.media_model_selection = Some(selection);
        self
    }

    pub fn media_model_selection(&self) -> Option<&vw_api_media::MediaModelSelection> {
        self.media_model_selection.as_ref()
    }

    pub fn with_media_image_sources(mut self, sources: Vec<String>) -> Self {
        self.media_image_sources = sources.into();
        self
    }

    pub fn media_image_source(&self, index: usize) -> Option<&str> {
        self.media_image_sources.get(index.checked_sub(1)?).map(String::as_str)
    }

    pub fn session(&self) -> &str {
        &self.session
    }

    pub fn agent_name(&self) -> Option<&str> {
        self.agent_name.as_deref()
    }

    pub fn with_agent_name(mut self, agent_name: impl Into<String>) -> Self {
        self.agent_name = Some(agent_name.into());
        self
    }

    pub fn root(&self) -> Option<&str> {
        self.root.as_deref()
    }

    pub fn root_path(&self) -> Option<PathBuf> {
        self.root.as_ref().map(PathBuf::from)
    }

    pub fn message_id(&self) -> Option<&str> {
        self.message_id.as_deref()
    }

    pub fn tool_call_id(&self) -> Option<&str> {
        self.tool_call_id.as_deref()
    }

    pub fn tool_discovery(&self) -> Option<Arc<H::ToolDiscoverySession>> {
        self.tool_discovery.clone()
    }

    pub fn with_tool_discovery(
        mut self,
        discovery: Arc<H::ToolDiscoverySession>,
    ) -> Self {
        self.tool_discovery = Some(discovery);
        self
    }

    pub fn with_tool_exposure_snapshot(
        mut self,
        ids: impl IntoIterator<Item = String>,
    ) -> Self {
        self.tool_exposure_snapshot = Some(Arc::new(ids.into_iter().collect()));
        self
    }

    pub fn with_live_tool_catalog(mut self, catalog: Arc<H::ToolCatalog>) -> Self {
        self.live_tool_catalog = Some(catalog);
        self
    }

    pub fn live_tool_catalog(&self) -> Option<Arc<H::ToolCatalog>> {
        self.live_tool_catalog.clone()
    }

    pub fn catalog_registry(&self) -> Option<Vec<Box<dyn tool_types::Tool>>> {
        self.tool_catalog
            .as_ref()
            .map(|catalog| H::catalog_registry(catalog))
    }

    pub fn with_tool_catalog(mut self, catalog: Arc<H::ToolCatalogSnapshot>) -> Self {
        self.tool_catalog = Some(catalog);
        self
    }

    pub fn tool_catalog(&self) -> Option<&Arc<H::ToolCatalogSnapshot>> {
        self.tool_catalog.as_ref()
    }

    fn tool_is_authorized(&self, id: &str) -> bool {
        self.delegated_tool_is_allowed(id)
            && self.tool_catalog.as_ref().is_none_or(|catalog| H::catalog_authorizes(catalog, id))
            && self.tool_discovery.as_ref().is_none_or(|discovery| H::discovery_authorizes(discovery, id))
    }

    pub fn tool_is_exposed(&self, id: &str) -> bool {
        self.tool_is_authorized(id)
            && self.tool_exposure_snapshot.as_ref().is_none_or(|ids| ids.contains(id))
    }

    pub fn tool_is_delegable(&self, id: &str) -> bool {
        self.tool_is_authorized(id)
            && (self.tool_exposure_snapshot.as_ref().is_none_or(|ids| ids.contains(id))
                || (self.tool_is_exposed("tool_search")
                    && self.tool_discovery.as_ref().is_some_and(|discovery| {
                        H::discovery_deferred_builtin(discovery, id)
                    })))
    }

    pub fn full_access_enabled(&self) -> bool {
        self.full_access_enabled
    }

    pub fn security(&self) -> Option<&H::SecurityPolicy> {
        self.security.as_deref()
    }

    pub fn approval_manager(&self) -> Option<&H::ApprovalManager> {
        self.approval.as_deref()
    }

    pub fn messages_view(&self) -> Option<&[ChatMessage]> {
        self.messages_view.as_deref().map(Vec::as_slice)
    }

    pub fn explicitly_requested_skills(&self) -> &BTreeSet<String> {
        self.explicitly_requested_skills.as_ref()
    }

    pub fn is_skill_explicitly_requested(&self, name: &str) -> bool {
        self.explicitly_requested_skills.contains(&name.trim().to_lowercase())
    }

    pub fn trusted_user_selected_skills(&self) -> &BTreeSet<String> {
        self.trusted_user_selected_skills.as_ref()
    }

    pub fn delegate_skill_policy(
        &self,
    ) -> Option<(DelegateCapabilityPolicy, &BTreeSet<String>)> {
        self.delegate_skill_policy
            .map(|policy| (policy, self.delegate_default_allowed_skills.as_ref()))
    }

    pub fn read_state_handle(&self) -> Arc<Mutex<FileReadStateCache>> {
        self.read_state.clone()
    }

    pub fn read_state_snapshot(&self) -> FileReadStateCache {
        self.read_state.lock().unwrap_or_else(|error| error.into_inner()).clone()
    }

    pub fn merge_read_state(&self, other: &FileReadStateCache) {
        self.read_state.lock().unwrap_or_else(|error| error.into_inner()).merge(other);
    }

    pub fn observer(&self) -> Option<&Arc<H::Observer>> {
        self.observer.as_ref()
    }

    pub fn progress_tx(&self) -> Option<&Sender<String>> {
        self.progress_tx.as_ref()
    }

    pub fn abort_token(&self) -> Option<&CancellationToken> {
        self.abort_token.as_ref()
    }

    pub fn hook_runner(&self) -> Option<&H::HookRunner> {
        self.hook_runner.as_deref()
    }

    pub fn non_cli_approval_context(&self) -> Option<&crate::approval::NonCliApprovalContext> {
        self.non_cli_approval_context.as_ref()
    }

    pub fn channel(&self) -> Option<&str> {
        self.channel.as_deref()
    }

    pub fn provider(&self) -> Option<&str> {
        self.provider.as_deref()
    }

    pub fn model(&self) -> Option<&str> {
        self.model.as_deref()
    }

    pub fn turn_id(&self) -> Option<&str> {
        self.turn_id.as_deref()
    }

    pub fn iteration(&self) -> usize {
        self.iteration
    }

    pub fn can_bypass_non_cli_approval(&self, tool: &str) -> bool {
        self.bypass_non_cli_approval_for_turn()
            && !matches!(tool, "knowledge_create" | "knowledge_import" | "knowledge_reindex")
    }

    pub fn bypass_non_cli_approval_for_turn(&self) -> bool {
        self.bypass_non_cli_approval_for_turn
    }

    pub fn workflow_state(&self) -> WorkflowState {
        let workflow = self.workflow.lock().unwrap_or_else(|error| error.into_inner());
        WorkflowState {
            worktree: workflow.worktree.clone(),
            #[cfg(not(target_arch = "wasm32"))]
            worktree_use: None,
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn with_run_worktree_owner(mut self, owner: crate::run_worktree::RunWorktreeOwner) -> Self {
        self.run_worktree_owner = Some(owner);
        self
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn run_worktree_owner(&self) -> Option<&crate::run_worktree::RunWorktreeOwner> {
        self.run_worktree_owner.as_ref()
    }

    pub fn as_task_reply(mut self) -> Self {
        self.task_reply = true;
        self.chat_knowledge = None;
        self
    }

    pub fn is_task_reply(&self) -> bool {
        self.task_reply
    }

    pub fn worktree_binding_state(&self) -> WorktreeBindingState {
        self.workflow_state().worktree
    }

    pub fn bind_worktree(
        &self,
        directory: String,
        name: String,
        branch: String,
    ) -> anyhow::Result<WorktreeBindingState> {
        let mut workflow = self.workflow.lock().unwrap_or_else(|error| error.into_inner());
        if workflow.worktree.directory.is_some() {
            anyhow::bail!("a worktree is already bound to this session");
        }
        #[cfg(not(target_arch = "wasm32"))]
        let worktree_use =
            H::use_lease(Path::new(&directory))?.map(Arc::new);
        workflow.worktree = WorktreeBindingState {
            directory: Some(directory),
            name: Some(name),
            branch: Some(branch),
            entered_at_ms: Some(current_time_ms()),
        };
        #[cfg(not(target_arch = "wasm32"))]
        {
            workflow.worktree_use = worktree_use;
        }
        Ok(workflow.worktree.clone())
    }

    pub fn clear_worktree_binding(&self) -> WorktreeBindingState {
        let mut workflow = self.workflow.lock().unwrap_or_else(|error| error.into_inner());
        workflow.worktree = WorktreeBindingState::default();
        #[cfg(not(target_arch = "wasm32"))]
        drop(workflow.worktree_use.take());
        workflow.worktree.clone()
    }

    pub fn with_root(mut self, root: Option<String>) -> Self {
        self.root = root;
        self
    }

    pub fn with_message_id(mut self, message_id: impl Into<String>) -> Self {
        self.message_id = Some(message_id.into());
        self
    }

    pub fn with_tool_call_id(mut self, tool_call_id: impl Into<String>) -> Self {
        self.tool_call_id = Some(tool_call_id.into());
        self
    }

    pub fn with_full_access_enabled(mut self, full_access_enabled: bool) -> Self {
        self.full_access_enabled = full_access_enabled;
        self
    }

    pub fn with_security(mut self, security: Arc<H::SecurityPolicy>) -> Self {
        self.security = Some(security);
        self
    }

    pub fn with_approval(mut self, approval: Arc<H::ApprovalManager>) -> Self {
        self.approval = Some(approval);
        self
    }

    pub fn with_messages_view(mut self, messages: Vec<ChatMessage>) -> Self {
        self.messages_view = Some(Arc::new(messages));
        self
    }

    pub fn with_explicitly_requested_skills<I, S>(mut self, skills: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.explicitly_requested_skills = Arc::new(
            skills
                .into_iter()
                .map(|skill| skill.as_ref().trim().to_lowercase())
                .filter(|skill| !skill.is_empty())
                .collect(),
        );
        self
    }

    pub fn with_trusted_user_selected_skills<I, S>(mut self, skills: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.trusted_user_selected_skills = Arc::new(normalize_capability_selection(skills));
        self
    }

    pub fn with_delegate_skill_policy<I, S>(
        mut self,
        policy: DelegateCapabilityPolicy,
        default_skills: I,
    ) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.delegate_skill_policy = Some(policy);
        self.delegate_default_allowed_skills =
            Arc::new(normalize_capability_selection(default_skills));
        self
    }

    pub fn with_read_state_handle(mut self, read_state: Arc<Mutex<FileReadStateCache>>) -> Self {
        self.read_state = read_state;
        self
    }

    pub fn with_workflow_handle(mut self, workflow: Arc<Mutex<WorkflowState>>) -> Self {
        self.workflow = workflow;
        self
    }

    pub fn with_pending_image_reloads_handle(
        mut self,
        pending_image_reloads: Arc<Mutex<PendingImageReloadQueue>>,
    ) -> Self {
        self.pending_image_reloads = pending_image_reloads;
        self
    }

    pub fn set_image_asset_scope(&self, scope: &H::ImageAssetScope) {
        let mut queue =
            self.pending_image_reloads.lock().unwrap_or_else(|error| error.into_inner());
        queue.set_scope_key(H::image_scope_key(scope));
    }

    pub fn pending_image_reloads_handle(&self) -> Arc<Mutex<PendingImageReloadQueue>> {
        Arc::clone(&self.pending_image_reloads)
    }

    pub fn enqueue_pending_image_reload(&self, image_id: &H::ImageAssetId) -> Result<(), String> {
        let mut queue =
            self.pending_image_reloads.lock().unwrap_or_else(|error| error.into_inner());
        queue.enqueue(H::image_id_str(image_id))
    }

    pub fn peek_pending_image_reloads(&self) -> Vec<String> {
        let queue = self.pending_image_reloads.lock().unwrap_or_else(|error| error.into_inner());
        queue.peek().to_vec()
    }

    pub fn clear_pending_image_reloads(&self) {
        let mut queue =
            self.pending_image_reloads.lock().unwrap_or_else(|error| error.into_inner());
        queue.clear();
    }

    pub fn image_asset_scope_key(&self) -> Option<String> {
        let queue = self.pending_image_reloads.lock().unwrap_or_else(|error| error.into_inner());
        queue.scope_key().map(ToOwned::to_owned)
    }

    pub fn with_observer(mut self, observer: Arc<H::Observer>) -> Self {
        self.observer = Some(observer);
        self
    }

    pub fn with_progress_tx(mut self, progress_tx: Sender<String>) -> Self {
        self.progress_tx = Some(progress_tx);
        self
    }

    pub fn with_abort_token(mut self, abort_token: CancellationToken) -> Self {
        self.abort_token = Some(abort_token);
        self
    }

    pub fn plugin_snapshot(
        &self,
    ) -> Option<&Arc<H::PluginSessionSnapshot>> {
        self.plugin_snapshot.as_ref()
    }

    pub fn with_plugin_snapshot(
        mut self,
        snapshot: Arc<H::PluginSessionSnapshot>,
    ) -> Self {
        self.plugin_snapshot = Some(snapshot);
        self
    }

    pub fn with_hook_runner(mut self, hook_runner: Arc<H::HookRunner>) -> Self {
        self.hook_runner = Some(hook_runner);
        self
    }

    pub fn with_non_cli_approval_context(
        mut self,
        non_cli_approval_context: crate::approval::NonCliApprovalContext,
    ) -> Self {
        self.non_cli_approval_context = Some(non_cli_approval_context);
        self
    }

    pub fn with_channel(mut self, channel: impl Into<String>) -> Self {
        self.channel = Some(channel.into());
        self
    }

    pub fn with_provider(mut self, provider: impl Into<String>) -> Self {
        self.provider = Some(provider.into());
        self
    }

    pub fn with_model(mut self, model: impl Into<String>) -> Self {
        self.model = Some(model.into());
        self
    }

    pub fn with_turn_id(mut self, turn_id: impl Into<String>) -> Self {
        self.async_hooks = Arc::default();
        self.hook_contexts = Arc::default();
        let turn_id = turn_id.into();
        if self.turn_id.as_ref().is_some_and(|previous| previous != &turn_id) {
            self.chat_knowledge = None;
        }
        self.turn_id = Some(turn_id);
        self
    }

    pub fn with_iteration(mut self, iteration: usize) -> Self {
        self.iteration = iteration;
        self
    }

    pub fn with_bypass_non_cli_approval_for_turn(mut self, bypass: bool) -> Self {
        self.bypass_non_cli_approval_for_turn = bypass;
        self
    }

    pub fn workspace_root(&self) -> Option<PathBuf> {
        self.worktree_binding_state()
            .directory
            .map(PathBuf::from)
            .or_else(|| self.root_path())
            .or_else(|| self.security().map(|security| H::security_workspace(security)))
    }
}

fn normalize_capability_selection<I, S>(selection: I) -> BTreeSet<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    selection
        .into_iter()
        .map(|item| item.as_ref().trim().to_lowercase())
        .filter(|item| !item.is_empty())
        .collect()
}

fn current_time_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

pub async fn scope_tool_use_context<H: ContextHost, F, T>(context: Arc<ToolUseContext<H>>, future: F) -> T
where
    F: Future<Output = T>,
{
    H::task_local().scope(context, future).await
}

pub fn scope_tool_use_context_sync<H: ContextHost, T>(
    context: Arc<ToolUseContext<H>>,
    body: impl FnOnce() -> T,
) -> T {
    H::task_local().sync_scope(context, body)
}

pub fn current_tool_use_context<H: ContextHost>() -> Option<Arc<ToolUseContext<H>>> {
    H::task_local().try_with(Clone::clone).ok()
}

pub fn enqueue_current_pending_image_reload<H: ContextHost>(image_id: &H::ImageAssetId) -> Result<(), String> {
    let context = current_tool_use_context::<H>()
        .ok_or_else(|| "image_asset_read requires an active tool use context".to_string())?;
    context.enqueue_pending_image_reload(image_id)
}

pub fn current_read_state_for_path<H: ContextHost>(path: impl AsRef<Path>) -> Option<FileReadStateEntry> {
    let context = current_tool_use_context::<H>()?;
    let root = context.workspace_root();
    let read_state = context.read_state_handle();
    let mut read_state = read_state.lock().unwrap_or_else(|error| error.into_inner());
    read_state.get(root.as_deref(), path)
}

pub fn note_current_read_state<H: ContextHost>(
    path: impl AsRef<Path>,
    bytes_read: usize,
    partial_view: bool,
    offset: Option<usize>,
    limit: Option<usize>,
    snapshot: Option<FileSnapshot>,
) -> Option<PathBuf> {
    let context = current_tool_use_context::<H>()?;
    let root = context.workspace_root();
    let read_state = context.read_state_handle();
    let mut read_state = read_state.lock().unwrap_or_else(|error| error.into_inner());
    Some(read_state.note_read(
        root.as_deref(),
        path,
        bytes_read,
        partial_view,
        offset,
        limit,
        snapshot,
    ))
}

pub fn invalidate_current_read_state<H: ContextHost>(path: impl AsRef<Path>) -> Option<FileReadStateEntry> {
    let context = current_tool_use_context::<H>()?;
    let root = context.workspace_root();
    let read_state = context.read_state_handle();
    let mut read_state = read_state.lock().unwrap_or_else(|error| error.into_inner());
    read_state.invalidate(root.as_deref(), path)
}

pub fn normalize_path_for_context<H: ContextHost>(context: &ToolUseContext<H>, path: impl AsRef<Path>) -> PathBuf {
    let root = context.workspace_root();
    FileReadStateCache::normalized_path(root.as_deref(), path)
}

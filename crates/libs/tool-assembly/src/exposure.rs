use crate::{ToolSpec, ids, tool_search::TOOL_SEARCH_ID};
use agent_security::SecurityPolicy;
use config_agent::{BuiltinAgentKind, BuiltinAgentSpec, SHIJU_NATIVE_AGENT_KEY};
use permission_types::Action;
use tool_context::{context::ToolUseContext, host::ContextHost};
use vw_api_tools::{ToolExposure, ToolSource};

fn scheduling_tool(id: &str) -> bool {
    matches!(
        id,
        "schedule"
            | "cron_add"
            | "cron_list"
            | "cron_preview"
            | "cron_remove"
            | "cron_update"
            | "cron_run"
            | "cron_runs"
    )
}

pub(crate) fn knowledge_tool(id: &str) -> bool {
    matches!(
        id,
        "knowledge_list"
            | "knowledge_documents"
            | "knowledge_search"
            | "knowledge_read"
            | "knowledge_import"
            | "knowledge_status"
            | "knowledge_reindex"
    )
}

pub(crate) fn note_tool(id: &str) -> bool {
    matches!(id, config_tools::MEMO_CREATE_TOOL_ID | config_tools::STICKY_CREATE_TOOL_ID)
}

fn research_tool(id: &str) -> bool {
    ids::is_web_search_tool_id(id) || ids::is_web_fetch_tool_id(id)
}

pub(crate) fn registered_spec(mut spec: ToolSpec) -> ToolSpec {
    let id = spec.id.as_str();
    if spec.source == ToolSource::Builtin
        && spec.exposure == ToolExposure::Direct
        && (scheduling_tool(id)
            || knowledge_tool(id)
            || note_tool(id)
            || research_tool(id)
            || ids::is_browser_tool_id(id)
            || ids::is_browser_open_tool_id(id)
            || matches!(
                id,
                "http_request"
                    | "computer_control"
                    | ids::MEDIA_SUBMIT_TOOL_ID
                    | ids::MEDIA_STATUS_TOOL_ID
                    | "create_thread"
                    | "fork_thread"
                    | "list_threads"
                    | "read_thread"
                    | "wait_threads"
                    | "send_message_to_thread"
                    | "set_thread_title"
                    | "set_thread_archived"
                    | "set_thread_pinned"
                    | "read_task_board"
                    | "manage_task_board"
                    | "pdf_read"
                    | "screenshot"
                    | "image_asset_read"
                    | "Config"
                    | "McpStatus"
                    | "Sleep"
            ))
    {
        spec.exposure = ToolExposure::Deferred;
    }
    spec
}

fn coding_file_tool(spec: &ToolSpec) -> bool {
    spec.source == ToolSource::Builtin
        && spec.exposure == ToolExposure::Direct
        && matches!(spec.id.as_str(), "glob" | "grep" | "file_edit" | "file_write")
}

fn direct_builtin<'a>(specs: &'a [ToolSpec], id: &str) -> Option<&'a ToolSpec> {
    specs.iter().find(|spec| {
        spec.source == ToolSource::Builtin && spec.exposure.is_direct() && spec.id == id
    })
}

fn coding_tools(specs: &[ToolSpec]) -> Option<(&ToolSpec, &ToolSpec)> {
    direct_builtin(specs, TOOL_SEARCH_ID)?;
    direct_builtin(specs, "file_read")?;
    Some((direct_builtin(specs, "bash")?, direct_builtin(specs, "apply_patch")?))
}

pub fn static_prompt_specs(specs: Vec<ToolSpec>) -> Vec<ToolSpec> {
    let mut specs = TurnToolExposure::default().apply(specs);
    if coding_tools(&specs).is_some() {
        specs.retain(|spec| !coding_file_tool(spec));
    }
    crate::tool_search::ToolDiscoverySession::new(specs).exposed_specs()
}

#[derive(Default)]
pub struct TurnToolExposure {
    agent: Option<&'static BuiltinAgentSpec>,
    media: bool,
    selected_tools: std::collections::BTreeSet<String>,
    scheduled: bool,
    task_reply: bool,
    delegated: bool,
    can_move: bool,
    search_denied: bool,
    batch_denied: bool,
    pdf: bool,
    image: bool,
}

impl TurnToolExposure {
    pub fn new<H: ContextHost<SecurityPolicy = SecurityPolicy>>(
        context: &ToolUseContext<H>,
        query: &str,
    ) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let (scheduled, can_move) = (
            context.run_worktree_owner().is_some(),
            context
                .run_worktree_owner()
                .is_some_and(|owner| owner.can_move_workflow_step(context.session())),
        );
        #[cfg(target_arch = "wasm32")]
        let (scheduled, can_move) = (false, false);
        Self {
            agent: context.agent_name().and_then(config_agent::builtin_agent_spec),
            media: context.media_model_selection().is_some(),
            selected_tools: session_selected_tools(query),
            scheduled,
            task_reply: context.is_task_reply(),
            delegated: context.is_delegated(),
            can_move,
            search_denied: context.native_permission_action(TOOL_SEARCH_ID, &[], "*")
                == Action::Deny,
            batch_denied: context.native_permission_action("batch", &[], "*") == Action::Deny
                || context.security().is_some_and(|policy| !policy.can_act()),
            pdf: markers(query, "[DOCUMENT:").any(|path| {
                std::path::Path::new(path)
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
            }),
            image: markers(query, "[IMAGE:").next().is_some(),
        }
    }

    pub fn with_media_operation(mut self, selected: bool) -> Self {
        self.media |= selected;
        self
    }

    pub fn with_session_security(mut self, security: Option<&SecurityPolicy>) -> Self {
        self.batch_denied |= security.is_some_and(|policy| !policy.can_act());
        self
    }

    pub fn defer_coding_tools<H: ContextHost<SecurityPolicy = SecurityPolicy>>(
        &self,
        specs: &mut [ToolSpec],
        context: &ToolUseContext<H>,
        security: Option<&SecurityPolicy>,
    ) {
        if self
            .agent
            .is_some_and(|agent| !matches!(agent.key, "main" | "coder" | SHIJU_NATIVE_AGENT_KEY))
            || self.scheduled
            || self.task_reply
            || self.search_denied
        {
            return;
        }
        let Some(security) = security else { return };
        let Some((shell, patch)) = coding_tools(specs) else { return };
        if H::needs_approval(context, &shell.id)
            || context.native_permission_action(&patch.id, &patch.aliases, "*") == Action::Deny
        {
            return;
        }
        let permitted = |command: &str| {
            context.native_permission_action(&shell.id, &shell.aliases, command) == Action::Allow
                && std::iter::once(security).chain(context.delegated_security()).all(|policy| {
                    policy.can_act() && policy.validate_command_execution(command, false).is_ok()
                })
        };
        if (permitted("rg --files") || permitted("find . -type f"))
            && (permitted("rg -n pattern .") || permitted("grep -rn pattern ."))
        {
            for spec in specs.iter_mut().filter(|spec| {
                coding_file_tool(spec) && !self.selected_tools.contains(&spec.id)
            }) {
                spec.exposure = ToolExposure::Deferred;
            }
        }
    }

    fn defer_for_agent(&self, spec: &ToolSpec) -> bool {
        let Some(agent) = self.agent else { return false };
        let id = spec.id.as_str();
        if self.scheduled || self.task_reply || matches!(id, TOOL_SEARCH_ID | "batch") {
            return false;
        }
        match agent.kind {
            BuiltinAgentKind::Main => false,
            BuiltinAgentKind::Butler => !matches!(id, "file_read" | "skill" | "AskUserQuestion"),
            _ if agent.key == SHIJU_NATIVE_AGENT_KEY || agent.allowed_tools.is_empty() => false,
            _ => {
                !agent.allowed_tools.contains(&id)
                    && !spec
                        .aliases
                        .iter()
                        .any(|alias| agent.allowed_tools.contains(&alias.as_str()))
            }
        }
    }

    pub fn apply(&self, specs: Vec<ToolSpec>) -> Vec<ToolSpec> {
        let key = self.agent.map(|agent| agent.key);
        let butler = key == Some(config_agent::SHIJU_BUTLER_AGENT_KEY);
        specs
            .into_iter()
            .filter_map(|spec| {
                let mut spec = registered_spec(spec);
                let selected = self.selected_tools.contains(&spec.id);
                if spec.source == ToolSource::Client {
                    return Some(spec);
                }
                let direct = match spec.id.as_str() {
                    _ if spec.source == ToolSource::Mcp => false,
                    TOOL_SEARCH_ID if self.search_denied => return None,
                    "batch" if self.batch_denied || self.delegated => return None,
                    "move_workflow_step" if self.task_reply || !self.can_move => return None,
                    "manage_task_board" if self.scheduled || self.delegated => return None,
                    "read_task_board" => self.scheduled || self.task_reply,
                    "Config" | "McpStatus" => butler,
                    id if scheduling_tool(id) => butler || self.scheduled,
                    id if research_tool(id) => key == Some("researcher"),
                    "pdf_read" => self.pdf || matches!(key, Some("researcher" | "office-pdf")),
                    ids::MEDIA_SUBMIT_TOOL_ID | ids::MEDIA_STATUS_TOOL_ID => {
                        self.media || self.image
                    }
                    "image_asset_read" => self.image,
                    _ => false,
                };
                if direct || selected {
                    spec.exposure = match spec.exposure {
                        ToolExposure::Deferred => ToolExposure::Direct,
                        ToolExposure::DeferredModelOnly => ToolExposure::DirectModelOnly,
                        other => other,
                    };
                } else if spec.source == ToolSource::Builtin
                    && spec.exposure == ToolExposure::Direct
                    && self.defer_for_agent(&spec)
                {
                    spec.exposure = ToolExposure::Deferred;
                }
                Some(spec)
            })
            .collect()
    }
}

// Selection changes visibility only. The request catalog and permission checks still apply.
fn session_selected_tools(query: &str) -> std::collections::BTreeSet<String> {
    let Some((_, tail)) = query.rsplit_once("<session_control_selection>") else {
        return Default::default();
    };
    let Some((block, _)) = tail.split_once("</session_control_selection>") else {
        return Default::default();
    };
    block.lines()
        .filter_map(|line| {
            let line = line.trim();
            line.strip_prefix("工具：").or_else(|| line.strip_prefix("工具:"))
        })
        .flat_map(|items| items.split([',', '，']))
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .collect()
}

fn markers<'a>(query: &'a str, prefix: &'static str) -> impl Iterator<Item = &'a str> {
    query
        .split(prefix)
        .skip(1)
        .filter_map(|tail| tail.split_once(']').map(|(value, _)| value.trim()))
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
#[path = "exposure_tests.rs"]
mod tests;

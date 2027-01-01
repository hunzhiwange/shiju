use model_types::ModelLimit;
use serde_json::Value;
use session_port::ui_types as models;
use std::{collections::{HashMap, HashSet}, sync::Arc};
use tokio_util::sync::CancellationToken;
use tool_assembly::runtime::SessionToolset;
#[derive(Debug)]
pub struct Request<A, S> {
    pub stream: u64,

    pub session: String,

    pub query: String,

    pub root: Option<String>,

    pub model: Option<String>,

    pub options: Value,

    pub approval: Option<Arc<A>>,

    pub channel_name: Option<String>,

    pub non_cli_approval_context: Option<tool_context::approval::NonCliApprovalContext>,

    pub assistant_message_id: Option<String>,

    pub history: Vec<models::ChatMessage>,

    pub persist_app_session_artifacts: bool,

    pub app_session_scope: Option<String>,

    pub abort_token: Option<CancellationToken>,

    pub session_tools: SessionToolset,
    pub session_skills: S,
}

#[derive(Debug, Clone)]
pub struct ResolvedRequestModel {
    pub model: String,
    pub limit: ModelLimit,
    pub(crate) uses_relay: bool,
}

impl ResolvedRequestModel {
    pub fn new(model: String, limit: ModelLimit) -> Self {
        Self { model, limit, uses_relay: false }
    }

    pub fn step_event_model(&self) -> Option<&str> {
        Some(&self.model)
    }
}

#[derive(Default)]
pub struct ToolSessionState {
    pub knowledge: crate::runner_messages::KnowledgeTurn,
    pub seen: HashSet<u64>,

    pub non_todo_tool_runs: u64,

    pub todo_written: bool,
    pub todo_reminded: bool,

    pub agent_background_children: Vec<String>,

    pub computer_control_failures: HashMap<(String, &'static str), u8>,
}

impl ToolSessionState {
    pub(crate) fn record_computer_control(&mut self, input: &str, success: bool) {
        let args = serde_json::from_str::<Value>(input).unwrap_or(Value::Null);
        let bundle_id = args.pointer("/target/bundle_id").and_then(Value::as_str).unwrap_or("");
        let phase = match args.pointer("/action/action").and_then(Value::as_str) {
            Some("stop") => return,
            Some("native_observe") => "observe",
            Some("native_input") if args.pointer("/action/input/kind").and_then(Value::as_str) == Some("activate") => "activate",
            Some("native_input") => "input",
            _ => "invalid",
        };
        let key = (bundle_id.to_ascii_lowercase(), phase);
        if success {
            self.computer_control_failures.remove(&key);
        } else {
            let failures = self.computer_control_failures.entry(key).or_default();
            *failures = failures.saturating_add(1);
        }
    }

    pub(crate) fn computer_control_stalled(&self) -> bool {
        self.computer_control_failures.values().any(|failures| *failures >= 3)
    }
}

#[derive(Debug, Clone, Default)]
pub struct ToolProtocolOutput {
    pub success: bool,
    pub content_for_model: String,
    pub extra_messages: Vec<tool_types::ToolExtraMessage>,
}

impl<A, S: Clone> Clone for Request<A, S> {
    fn clone(&self) -> Self {
        Self {
            stream: self.stream,
            session: self.session.clone(),
            query: self.query.clone(),
            root: self.root.clone(),
            model: self.model.clone(),
            options: self.options.clone(),
            approval: self.approval.clone(),
            channel_name: self.channel_name.clone(),
            non_cli_approval_context: self.non_cli_approval_context.clone(),
            assistant_message_id: self.assistant_message_id.clone(),
            history: self.history.clone(),
            persist_app_session_artifacts: self.persist_app_session_artifacts,
            app_session_scope: self.app_session_scope.clone(),
            abort_token: self.abort_token.clone(),
            session_tools: self.session_tools.clone(),
            session_skills: self.session_skills.clone(),
        }
    }
}

#[cfg(test)]
#[path = "runner_types_tests.rs"]
mod runner_types_tests;

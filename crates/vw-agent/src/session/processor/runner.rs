//! Project scope composition and thin compatibility bindings for session-engine.
use super::runner_host::AgentRunnerHost;
#[cfg(test)]
use super::types::CompactionPhase;
use super::types::{Request, StreamEvent};
#[cfg(test)]
use super::types::ToolSessionState;
#[cfg(test)]
use super::{llm_runner, tools_exec};
use crate::session::prompt;
#[cfg(test)]
use crate::session::session::{Role, Session};
use serde_json::Value;
#[cfg(test)]
use session_engine::helpers::is_acp_request;
#[cfg(test)]
use session_engine::runner::{
    EMPTY_RESPONSE_RETRY_LIMIT, EMPTY_RESPONSE_RETRY_PROMPT,
};
#[cfg(test)]
use session_engine::runner_protocol::{
    delegated_skill_policy_resolution, prepare_context_before_llm_step,
};
#[cfg(test)]
use session_engine::runner_protocol::DesktopSessionProtocol;

pub fn run(req: Request, on_event: impl FnMut(StreamEvent) -> bool + Send + 'static) {
    run_with_persisted_history(req, None, None, on_event);
}

/// The gateway supplies the project of the session it admitted and reserved for this turn.
pub(crate) fn run_gateway_turn(
    req: Request,
    persisted_history: Option<Vec<Value>>,
    on_event: impl FnMut(StreamEvent) -> bool + Send + 'static,
) {
    let gateway_project = req.persist_app_session_artifacts
        .then(|| req.app_session_scope.clone())
        .flatten();
    run_with_persisted_history(req, persisted_history, gateway_project, on_event);
}

fn run_with_persisted_history(
    req: Request,
    persisted_history: Option<Vec<Value>>,
    gateway_project: Option<String>,
    mut on_event: impl FnMut(StreamEvent) -> bool + Send + 'static,
) {
    let Some(root) = req.root.as_deref().filter(|root| !root.trim().is_empty()) else {
        return run_in_project(req, persisted_history, gateway_project, on_event);
    };
    #[cfg(not(target_arch = "wasm32"))]
    let _worktree_use = match crate::worktree::registry::use_lease(std::path::Path::new(root)) {
        Ok(lease) => lease,
        Err(error) => {
            on_event(StreamEvent::Error(error.to_string()));
            return;
        }
    };
    let tenant = crate::session::ui_store::current_tenant_scope();
    let project =
        prompt::block_on(crate::project::from_directory(&tenant, std::path::Path::new(root)));
    match project {
        Ok((project, worktree)) => {
            let context = crate::project::instance::Context {
                directory: root.to_string(),
                worktree,
                project,
            };
            crate::project::instance::provide_context_sync(context, || {
                run_in_project(req, persisted_history, gateway_project, on_event)
            })
        }
        Err(error) => {
            on_event(StreamEvent::Error(format!("Failed to load request project: {error}")));
        }
    }
}

fn run_in_project(
    req: Request,
    persisted_history: Option<Vec<Value>>,
    _gateway_project: Option<String>,
    on_event: impl FnMut(StreamEvent) -> bool + Send + 'static,
) {
    #[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
    // Runner model selection can discover expired account grants before the ACP worker starts.
    if let Some(backend) = req.options.get("acp_agent").and_then(Value::as_str)
        && (backend == "auggie"
            || (matches!(backend, "aionrs" | "sigit") && req.channel_name.as_deref() == Some("desktop")))
        && let Err(error) = prompt::block_on(crate::session::llm::preflight_linux_reviewed_mcp(
            backend, &req.session, &req.options, _gateway_project.as_deref(),
        ))
    {
        let mut on_event = on_event;
        on_event(StreamEvent::Error(format!("acp: {error}")));
        return;
    }
    llm_runtime::prompt::TURN_CONNECTION_MODELS.sync_scope(Default::default(), || {
        session_engine::runner::run::<AgentRunnerHost>(req, persisted_history, on_event)
    });
}

#[cfg(test)]
#[path = "../../../../libs/session-engine/tests/host_suites/runner_tests.rs"]
mod runner_tests;

#[cfg(all(test, target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[path = "runner_review_tests.rs"]
mod review_tests;

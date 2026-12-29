//! Model-only planning for an admitted parent run. Never enter the tool loop.
use super::{Error, ToolUseContext};
use crate::session::processor::llm_runner;
use serde_json::json;
use session_engine::{
    collaboration::{
        plan::Plan,
        planner::{Failure, prepare},
    },
    compaction_budget::summary_output_budget,
    compaction_summary::request_input::input_budget,
};
use session_port::ui_types::TokenUsage;
use vw_api_session::{CollaborationAgent, CollaborationIntent};

/// The caller supplies the scoped catalog, latest visible proposal and remaining
/// run budget. Charge every completed response, including rejected proposals.
pub(crate) async fn plan(
    parent: &ToolUseContext,
    intent: &CollaborationIntent,
    catalog: Vec<CollaborationAgent>,
    proposal: Option<(&str, u64)>,
    remaining_calls: usize,
    usage: &mut Vec<TokenUsage>,
) -> Result<Plan, Error> {
    let tenant = crate::session::ui_store::current_tenant_scope();
    if parent.tenant_scope() != tenant || parent.is_delegated() || parent.is_task_reply() {
        return Err(Error::Denied);
    }
    let token = parent.abort_token().ok_or(Error::MissingContext)?.child_token();
    let _cancel = token.clone().drop_guard();
    if token.is_cancelled() {
        return Err(Error::Cancelled);
    }
    let prepared = prepare(intent, catalog, proposal)?;
    if remaining_calls == 0 {
        return Err(Error::BudgetExceeded);
    }
    let model = parent.model().ok_or(Error::MissingModel)?;
    let model = parent.provider().map_or_else(|| model.to_owned(), |p| format!("{p}/{model}"));
    let (provider, id) = model.split_once('/').ok_or(Error::MissingModel)?;
    let limit = agent_provider::provider::get_model(provider, id)
        .await
        .map_err(|_| Error::MissingModel)?
        .limit;
    let options = json!({"disable_tools":true,"max_output_tokens":summary_output_budget(&limit)});
    let mut messages = prepared.messages(input_budget(&limit))?;
    for attempt in 0..remaining_calls.min(2) {
        if token.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let tenant = tenant.clone();
        let project =
            crate::project::instance::project().map(|project| crate::project::instance::Context {
                directory: crate::project::instance::directory(),
                worktree: crate::project::instance::worktree(),
                project,
            });
        let session = parent.session().to_owned();
        let cancel = token.clone();
        let input = messages.clone();
        let options = options.clone();
        let model = model.clone();
        let connections = llm_runtime::prompt::TURN_CONNECTION_MODELS.try_with(Clone::clone).ok();
        let response = tokio::task::spawn_blocking(move || {
            let call = crate::session::ui_store::with_tenant_scope(tenant, async move {
                let step = async move {
                    llm_runner::run_llm_step(
                        &session,
                        &input,
                        &[],
                        Some(model),
                        &options,
                        &[],
                        &Default::default(),
                        &mut |_| true,
                        Some(&cancel),
                    )
                };
                match project {
                    Some(ctx) => crate::project::instance::provide_context(ctx, step).await,
                    None => step.await,
                }
            });
            let handle = tokio::runtime::Handle::current();
            match connections {
                Some(models) => {
                    handle.block_on(llm_runtime::prompt::TURN_CONNECTION_MODELS.scope(models, call))
                }
                None => handle.block_on(call),
            }
        })
        .await
        .map_err(|_| Error::MissingEvidence)?;
        if let Ok(step) = &response {
            usage.push(step.usage.clone())
        }
        if token.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let step = response.map_err(|_| Error::MissingEvidence)?;
        if !step.tool_calls.is_empty() {
            return Err(Error::Denied);
        }
        match step.finish_reason.as_deref() {
            Some("length" | "max_tokens") => return Err(Error::BudgetExceeded),
            Some("tool_calls" | "function_call") => return Err(Error::Denied),
            Some("stop" | "end_turn") if !step.text.trim().is_empty() => {}
            _ => return Err(Error::Ambiguous),
        }
        match prepared.decode(&step.text) {
            Ok(plan) => return Ok(plan),
            Err(Failure::Clarify) => return Err(Error::Ambiguous),
            Err(Failure::Rejected(_)) => return Err(Error::InvalidInput),
            Err(Failure::Format) if attempt == 0 && remaining_calls > 1 => {
                messages.push(json!({"role":"user","content":"FORMAT_RETRY: Return only the required JSON array or null."}));
                if session_engine::compaction_summary::request_input::estimated_tokens(&messages)
                    > input_budget(&limit)
                {
                    return Err(Error::BudgetExceeded);
                }
            }
            Err(Failure::Format) => return Err(Error::InvalidInput),
        }
    }
    Err(Error::BudgetExceeded)
}

#[cfg(test)]
#[path = "planner_tests.rs"]
mod tests;

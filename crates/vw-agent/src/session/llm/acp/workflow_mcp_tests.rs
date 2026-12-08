use super::*;
use crate::tools::{RunWorktreeOwner, scope_tool_use_context};
use tool_context::run_worktree::RunWorktreePort;

struct StepActions(Arc<Mutex<Vec<bool>>>);

impl RunWorktreePort for StepActions {
    fn move_workflow_step(&self, return_to_previous: bool) -> anyhow::Result<Value> {
        self.0.lock().unwrap().push(return_to_previous);
        Ok(json!({"status_key": "review"}))
    }

    fn validate(&self) -> anyhow::Result<()> {
        Ok(())
    }
    fn claim_directory(&self, _: &str) -> anyhow::Result<()> {
        Ok(())
    }
    fn retain_unconfirmed(&self) -> anyhow::Result<()> {
        Ok(())
    }
    fn release_directories(&self) -> anyhow::Result<()> {
        Ok(())
    }
    fn record(
        &self,
        _: &tool_context::context::WorktreeBindingState,
        _: &str,
    ) -> anyhow::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn workflow_mcp_requires_current_step_authority_and_preserves_return_only()
-> anyhow::Result<()> {
    let session = format!("{SCHEDULER_EXECUTION_SESSION_PREFIX}mcp-test");
    let options = json!({});
    let mut parsed = ParsedAcpOptions { full_access: true, ..Default::default() };
    let actions = Arc::new(Mutex::new(Vec::new()));
    let owner = RunWorktreeOwner::new(StepActions(actions.clone()));
    let ordinary =
        Arc::new(ToolUseContext::new(&session, None).with_run_worktree_owner(owner.clone()));
    let lease = scope_tool_use_context(ordinary, mount(&session, &options, &mut parsed)).await?;
    assert!(lease.is_none());

    let owner = owner.for_workflow_run();
    let planning = Arc::new(
        ToolUseContext::new(&session, None)
            .with_run_worktree_owner(owner.clone().without_step_actions()),
    );
    let lease = scope_tool_use_context(planning, mount(&session, &options, &mut parsed)).await?;
    assert!(lease.is_none());
    assert!(parsed.workflow_mcp.is_none());

    let cancellation = CancellationToken::new();
    let owner = owner.for_step_finalization(
        session.clone(),
        true,
        cancellation.clone(),
        Arc::new(Default::default()),
    );
    let finalizing = Arc::new(
        ToolUseContext::new(&session, None)
            .with_run_worktree_owner(owner)
            .with_abort_token(cancellation.clone()),
    );
    let _lease = scope_tool_use_context(finalizing, mount(&session, &options, &mut parsed))
        .await?
        .expect("finalization MCP lease");
    let server = parsed.workflow_mcp.take().expect("workflow MCP mount");
    let client =
        reqwest::Client::builder().no_proxy().timeout(std::time::Duration::from_secs(5)).build()?;
    let request = |method: &str, params: Value| {
        client
            .post(&server.url)
            .json(&json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}))
    };
    let authenticated = |method: &str, params: Value| {
        request(method, params).header(header::AUTHORIZATION, server.headers[0].value.as_str())
    };
    let unauthenticated = request("tools/list", json!({})).send().await?;
    assert_eq!(unauthenticated.status(), StatusCode::UNAUTHORIZED);
    let list: Value =
        authenticated("tools/list", json!({})).send().await?.error_for_status()?.json().await?;
    assert_eq!(list["result"]["tools"][0]["name"], "move_workflow_step");

    for (action, rejected) in [("complete", true), ("return", false), ("return", true)] {
        let reply: Value = authenticated(
            "tools/call",
            json!({
                "name": "move_workflow_step", "arguments": {"action": action},
            }),
        )
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
        assert_eq!(reply["result"]["isError"].as_bool().unwrap_or(false), rejected);
        if !rejected {
            let result: Value =
                serde_json::from_str(reply["result"]["content"][0]["text"].as_str().unwrap())?;
            assert_eq!(result["status_key"], "review");
        }
    }
    assert_eq!(*actions.lock().unwrap(), vec![true]);
    cancellation.cancel();
    if let Ok(response) = authenticated("tools/list", json!({})).send().await {
        assert!(!response.status().is_success());
    }
    Ok(())
}

use super::*;
use agent_config::runtime::Config;
use agent_security::AutonomyLevel;
use serde_json::json;
use std::path::PathBuf;
use tempfile::TempDir;

async fn test_setup() -> (TempDir, Config, Arc<SecurityPolicy>) {
    let tmp = TempDir::new().unwrap();
    let workspace_dir: PathBuf = tmp.path().join("workspace");
    let config_path: PathBuf = tmp.path().join("vibewindow.json");
    let config = Config { workspace_dir, config_path, ..Config::default() };
    std::fs::create_dir_all(&config.workspace_dir).unwrap();
    let security = Arc::new(SecurityPolicy::from_config(&config.autonomy, &config.workspace_dir));
    (tmp, config, security)
}

#[tokio::test]
async fn tool_name_and_schema() {
    let (_tmp, config, security) = test_setup().await;
    let tool = ScheduleTool::new(security, config);
    assert_eq!(tool.name(), "schedule");
    let schema = tool.parameters_schema();
    assert!(schema["properties"]["action"].is_object());
}

#[tokio::test]
async fn list_empty() {
    let (_tmp, config, security) = test_setup().await;
    let tool = ScheduleTool::new(security, config);

    let result = tool.execute(json!({"action": "list"})).await.unwrap();
    assert!(result.success);
    assert!(result.output.contains("No scheduled jobs"));
}

#[tokio::test]
async fn create_get_and_cancel_roundtrip() {
    let (_tmp, config, security) = test_setup().await;
    let tool = ScheduleTool::new(security, config);

    let create = tool
        .execute(json!({
            "action": "create",
            "expression": "*/5 * * * *",
            "command": "echo hello"
        }))
        .await
        .unwrap();
    assert!(create.success);
    assert!(create.output.contains("Created recurring job"));

    let list = tool.execute(json!({"action": "list"})).await.unwrap();
    assert!(list.success);
    assert!(list.output.contains("echo hello"));

    let id = create.output.split_whitespace().nth(3).unwrap();

    let get = tool.execute(json!({"action": "get", "id": id})).await.unwrap();
    assert!(get.success);
    assert!(get.output.contains("echo hello"));

    let cancel = tool.execute(json!({"action": "cancel", "id": id})).await.unwrap();
    assert!(cancel.success);
}

#[tokio::test]
async fn once_and_pause_resume_aliases_work() {
    let (_tmp, config, security) = test_setup().await;
    let tool = ScheduleTool::new(security, config);

    let once = tool
        .execute(json!({
            "action": "once",
            "delay": "30m",
            "command": "echo delayed"
        }))
        .await
        .unwrap();
    assert!(once.success);

    let add = tool
        .execute(json!({
            "action": "add",
            "expression": "*/10 * * * *",
            "command": "echo recurring"
        }))
        .await
        .unwrap();
    assert!(add.success);

    let id = add.output.split_whitespace().nth(3).unwrap();
    let pause = tool.execute(json!({"action": "pause", "id": id})).await.unwrap();
    assert!(pause.success);

    let resume = tool.execute(json!({"action": "resume", "id": id})).await.unwrap();
    assert!(resume.success);
}

#[tokio::test]
async fn readonly_blocks_mutating_actions() {
    let tmp = TempDir::new().unwrap();
    let workspace_dir: PathBuf = tmp.path().join("workspace");
    let config_path: PathBuf = tmp.path().join("vibewindow.json");
    let config = Config {
        workspace_dir,
        config_path,
        autonomy: config_security::AutonomyConfig {
            level: AutonomyLevel::ReadOnly,
            ..Default::default()
        },
        ..Config::default()
    };
    std::fs::create_dir_all(&config.workspace_dir).unwrap();
    let security = Arc::new(SecurityPolicy::from_config(&config.autonomy, &config.workspace_dir));

    let tool = ScheduleTool::new(security, config);

    let blocked = tool
        .execute(json!({
            "action": "create",
            "expression": "* * * * *",
            "command": "echo blocked"
        }))
        .await
        .unwrap();
    assert!(!blocked.success);
    assert!(blocked.error.as_deref().unwrap().contains("read-only"));

    let list = tool.execute(json!({"action": "list"})).await.unwrap();
    assert!(list.success);
}

#[tokio::test]
async fn unknown_action_returns_failure() {
    let (_tmp, config, security) = test_setup().await;
    let tool = ScheduleTool::new(security, config);

    let result = tool.execute(json!({"action": "explode"})).await.unwrap();
    assert!(!result.success);
    assert!(result.error.as_deref().unwrap().contains("Unknown action"));
}

#[tokio::test]
async fn mutating_actions_fail_when_cron_disabled() {
    let tmp = TempDir::new().unwrap();
    let workspace_dir: PathBuf = tmp.path().join("workspace");
    let config_path: PathBuf = tmp.path().join("vibewindow.json");
    let mut config = Config { workspace_dir, config_path, ..Config::default() };
    config.cron.enabled = false;
    std::fs::create_dir_all(&config.workspace_dir).unwrap();
    let security = Arc::new(SecurityPolicy::from_config(&config.autonomy, &config.workspace_dir));
    let tool = ScheduleTool::new(security, config);

    let create = tool
        .execute(json!({
            "action": "create",
            "expression": "*/5 * * * *",
            "command": "echo hello"
        }))
        .await
        .unwrap();

    assert!(!create.success);
    assert!(create.error.as_deref().unwrap_or_default().contains("cron is disabled"));
}

#[tokio::test]
async fn create_blocks_disallowed_command() {
    let tmp = TempDir::new().unwrap();
    let mut config = Config {
        workspace_dir: tmp.path().join("workspace"),
        config_path: tmp.path().join("vibewindow.json"),
        ..Config::default()
    };
    config.autonomy.level = AutonomyLevel::Supervised;
    config.autonomy.allowed_commands = vec!["echo".into()];
    std::fs::create_dir_all(&config.workspace_dir).unwrap();
    let security = Arc::new(SecurityPolicy::from_config(&config.autonomy, &config.workspace_dir));
    let tool = ScheduleTool::new(security, config);

    let result = tool
        .execute(json!({
            "action": "create",
            "expression": "*/5 * * * *",
            "command": "curl https://example.com"
        }))
        .await
        .unwrap();

    assert!(!result.success);
    assert!(result.error.as_deref().unwrap_or_default().contains("not allowed"));
}

#[tokio::test]
async fn medium_risk_create_requires_approval() {
    let tmp = TempDir::new().unwrap();
    let mut config = Config {
        workspace_dir: tmp.path().join("workspace"),
        config_path: tmp.path().join("vibewindow.json"),
        ..Config::default()
    };
    config.autonomy.level = AutonomyLevel::Supervised;
    config.autonomy.allowed_commands = vec!["touch".into()];
    config.autonomy.require_approval_for_medium_risk = true;
    std::fs::create_dir_all(&config.workspace_dir).unwrap();
    let security = Arc::new(SecurityPolicy::from_config(&config.autonomy, &config.workspace_dir));
    let tool = ScheduleTool::new(security, config);

    let denied = tool
        .execute(json!({
            "action": "create",
            "expression": "*/5 * * * *",
            "command": "touch schedule-policy-test"
        }))
        .await
        .unwrap();
    assert!(!denied.success);
    assert!(denied.error.as_deref().unwrap_or_default().contains("explicit approval"));

    let approved = tool
        .execute(json!({
            "action": "create",
            "expression": "*/5 * * * *",
            "command": "touch schedule-policy-test",
            "approved": true
        }))
        .await
        .unwrap();
    assert!(approved.success, "{:?}", approved.error);
}

#[tokio::test]
async fn execute_rejects_missing_action_and_required_ids() {
    let (_tmp, config, security) = test_setup().await;
    let tool = ScheduleTool::new(security, config);

    let missing_action = tool.execute(json!({})).await.expect_err("action is required");
    assert!(missing_action.to_string().contains("Missing 'action' parameter"));

    for action in ["get", "cancel", "pause", "resume"] {
        let error = tool
            .execute(json!({ "action": action }))
            .await
            .expect_err("mutating and lookup actions require an id");
        assert!(error.to_string().contains("Missing 'id' parameter"));
    }
}

#[tokio::test]
async fn create_like_actions_reject_invalid_parameter_combinations() {
    let (_tmp, config, security) = test_setup().await;
    let tool = ScheduleTool::new(security, config);

    let cases = [
        (json!({ "action": "create", "command": "echo missing schedule" }), "Exactly one of"),
        (
            json!({
                "action": "create",
                "expression": "* * * * *",
                "delay": "1m",
                "command": "echo conflicting"
            }),
            "Exactly one of",
        ),
        (
            json!({ "action": "add", "delay": "1m", "command": "echo invalid add" }),
            "requires 'expression'",
        ),
        (json!({ "action": "once", "command": "echo missing time" }), "requires exactly one"),
        (
            json!({
                "action": "once",
                "delay": "1m",
                "run_at": "2030-01-01T00:00:00Z",
                "command": "echo conflicting once"
            }),
            "either delay or run_at",
        ),
    ];

    for (input, expected_error) in cases {
        let result = tool.execute(input).await.expect("shape errors are tool results");
        assert!(!result.success);
        assert!(result.error.as_deref().is_some_and(|error| error.contains(expected_error)));
    }
}

#[tokio::test]
async fn create_rejects_blank_command_and_invalid_run_at() {
    let (_tmp, config, security) = test_setup().await;
    let tool = ScheduleTool::new(security, config);

    let blank_command = tool
        .execute(json!({
            "action": "create",
            "expression": "* * * * *",
            "command": "   "
        }))
        .await
        .expect_err("blank commands are invalid arguments");
    assert!(blank_command.to_string().contains("Missing or empty 'command' parameter"));

    let invalid_run_at = tool
        .execute(json!({
            "action": "create",
            "run_at": "not-a-timestamp",
            "command": "echo invalid timestamp"
        }))
        .await
        .expect_err("invalid RFC3339 timestamps are rejected");
    assert!(invalid_run_at.to_string().contains("Invalid run_at timestamp"));
}

#[tokio::test]
async fn missing_jobs_return_failures_for_lookup_and_mutations() {
    let (_tmp, config, security) = test_setup().await;
    let tool = ScheduleTool::new(security, config);

    for action in ["get", "cancel", "pause", "resume"] {
        let result = tool
            .execute(json!({ "action": action, "id": "missing-job" }))
            .await
            .expect("missing jobs are represented as tool failures");
        assert!(!result.success);
        assert!(result.error.is_some());
    }
}

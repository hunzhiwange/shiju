use crate::*;
use agent_security::SecurityPolicy;
use std::sync::Arc;
use tool_types::Tool;
use agent_config::runtime::Config;
use agent_cron::list_jobs;
use agent_security::AutonomyLevel;
use serde_json::json;
use tempfile::TempDir;

async fn test_config(tmp: &TempDir) -> Arc<Config> {
    let config = Config {
        workspace_dir: tmp.path().join("workspace"),
        config_path: tmp.path().join("vibewindow.json"),
        ..Config::default()
    };
    tokio::fs::create_dir_all(&config.workspace_dir).await.unwrap();
    Arc::new(config)
}

fn test_security(cfg: &Config) -> Arc<SecurityPolicy> {
    Arc::new(SecurityPolicy::from_config(&cfg.autonomy, &cfg.workspace_dir))
}

#[tokio::test]
async fn adds_shell_job() {
    let tmp = TempDir::new().unwrap();
    let cfg = test_config(&tmp).await;
    let tool = CronAddTool::new(cfg.clone(), test_security(&cfg));

    let result = tool
        .execute(json!({
            "schedule": { "kind": "cron", "expr": "*/5 * * * *" },
            "job_type": "shell",
            "command": "echo ok"
        }))
        .await
        .unwrap();

    assert!(result.success, "{:?}", result.error);
    assert!(result.output.contains("next_run"));
}

#[tokio::test]
async fn blocks_disallowed_shell_command() {
    let tmp = TempDir::new().unwrap();

    let mut config = Config {
        workspace_dir: tmp.path().join("workspace"),
        config_path: tmp.path().join("vibewindow.json"),
        ..Config::default()
    };
    config.autonomy.allowed_commands = vec!["echo".into()];
    config.autonomy.level = AutonomyLevel::Supervised;
    tokio::fs::create_dir_all(&config.workspace_dir).await.unwrap();
    let cfg = Arc::new(config);
    let tool = CronAddTool::new(cfg.clone(), test_security(&cfg));

    let result = tool
        .execute(json!({
            "schedule": { "kind": "cron", "expr": "*/5 * * * *" },
            "job_type": "shell",
            "command": "curl https://example.com"
        }))
        .await
        .unwrap();

    assert!(!result.success);
    assert!(result.error.unwrap_or_default().contains("not allowed"));
}

#[tokio::test]
async fn blocks_mutation_in_read_only_mode() {
    let tmp = TempDir::new().unwrap();

    let mut config = Config {
        workspace_dir: tmp.path().join("workspace"),
        config_path: tmp.path().join("vibewindow.json"),
        ..Config::default()
    };
    config.autonomy.level = AutonomyLevel::ReadOnly;
    std::fs::create_dir_all(&config.workspace_dir).unwrap();
    let cfg = Arc::new(config);
    let tool = CronAddTool::new(cfg.clone(), test_security(&cfg));

    let result = tool
        .execute(json!({
            "schedule": { "kind": "cron", "expr": "*/5 * * * *" },
            "job_type": "shell",
            "command": "echo ok"
        }))
        .await
        .unwrap();

    assert!(!result.success);
    let error = result.error.unwrap_or_default();
    assert!(error.contains("read-only") || error.contains("not allowed"));
}

#[tokio::test]
async fn medium_risk_shell_command_requires_approval() {
    let tmp = TempDir::new().unwrap();

    let mut config = Config {
        workspace_dir: tmp.path().join("workspace"),
        config_path: tmp.path().join("vibewindow.json"),
        ..Config::default()
    };
    config.autonomy.allowed_commands = vec!["touch".into()];
    config.autonomy.level = AutonomyLevel::Supervised;
    config.autonomy.require_approval_for_medium_risk = true;
    std::fs::create_dir_all(&config.workspace_dir).unwrap();
    let cfg = Arc::new(config);
    let tool = CronAddTool::new(cfg.clone(), test_security(&cfg));

    let denied = tool
        .execute(json!({
            "schedule": { "kind": "cron", "expr": "*/5 * * * *" },
            "job_type": "shell",
            "command": "touch cron-approval-test"
        }))
        .await
        .unwrap();
    assert!(!denied.success);
    assert!(denied.error.unwrap_or_default().contains("explicit approval"));

    let approved = tool
        .execute(json!({
            "schedule": { "kind": "cron", "expr": "*/5 * * * *" },
            "job_type": "shell",
            "command": "touch cron-approval-test",
            "approved": true
        }))
        .await
        .unwrap();
    assert!(approved.success, "{:?}", approved.error);
}

#[tokio::test]
async fn rejects_invalid_schedule() {
    let tmp = TempDir::new().unwrap();
    let cfg = test_config(&tmp).await;
    let tool = CronAddTool::new(cfg.clone(), test_security(&cfg));

    let result = tool
        .execute(json!({
            "schedule": { "kind": "every", "every_ms": 0 },
            "job_type": "shell",
            "command": "echo nope"
        }))
        .await
        .unwrap();

    assert!(!result.success);
    assert!(result.error.unwrap_or_default().contains("every_ms must be > 0"));
}

#[tokio::test]
async fn agent_job_requires_prompt() {
    let tmp = TempDir::new().unwrap();
    let cfg = test_config(&tmp).await;
    let tool = CronAddTool::new(cfg.clone(), test_security(&cfg));

    let result = tool
        .execute(json!({
            "schedule": { "kind": "cron", "expr": "*/5 * * * *" },
            "job_type": "agent"
        }))
        .await
        .unwrap();
    assert!(!result.success);
    assert!(result.error.unwrap_or_default().contains("Missing 'prompt'"));
}

#[tokio::test]
async fn agent_job_inherits_execution_project_and_full_access() {
    let tmp = TempDir::new().unwrap();
    let cfg = test_config(&tmp).await;
    let project_path = tmp.path().join("current-project");
    std::fs::create_dir_all(&project_path).unwrap();
    let tool = CronAddTool::new(cfg.clone(), test_security(&cfg))
        .with_execution_defaults(&project_path, true);

    let result = tool
        .execute(json!({
            "schedule": { "kind": "every", "every_ms": 60_000 },
            "job_type": "agent",
            "prompt": "analyze the current project"
        }))
        .await
        .unwrap();

    assert!(result.success, "{:?}", result.error);
    let jobs = list_jobs(&cfg).unwrap();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].project_path.as_deref(), Some(project_path.to_string_lossy().as_ref()));
    assert!(jobs[0].full_access);
}

#[tokio::test]
async fn agent_job_explicit_execution_options_override_defaults() {
    let tmp = TempDir::new().unwrap();
    let cfg = test_config(&tmp).await;
    let default_project = tmp.path().join("default-project");
    let explicit_project = tmp.path().join("explicit-project");
    let tool = CronAddTool::new(cfg.clone(), test_security(&cfg))
        .with_execution_defaults(&default_project, true);

    let result = tool
        .execute(json!({
            "schedule": { "kind": "every", "every_ms": 60_000 },
            "job_type": "agent",
            "prompt": "analyze another project",
            "project_path": explicit_project.to_string_lossy(),
            "full_access": false
        }))
        .await
        .unwrap();

    assert!(result.success, "{:?}", result.error);
    let jobs = list_jobs(&cfg).unwrap();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].project_path.as_deref(), Some(explicit_project.to_string_lossy().as_ref()));
    assert!(!jobs[0].full_access);
}

#[tokio::test]
async fn scheduled_job_cannot_escalate_a_restricted_session() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp).await;
    let tool = CronAddTool::new(config.clone(), test_security(&config))
        .with_execution_defaults(&config.workspace_dir, false);
    let result = tool
        .execute(json!({
            "schedule": {"kind": "every", "every_ms": 60_000},
            "job_type": "agent",
            "prompt": "Summarize this project",
            "full_access": true
        }))
        .await
        .unwrap();

    assert!(!result.success);
    assert!(list_jobs(&config).unwrap().is_empty());
}

#[tokio::test]
async fn rejects_unknown_job_type() {
    let tmp = TempDir::new().unwrap();
    let cfg = test_config(&tmp).await;
    let tool = CronAddTool::new(cfg.clone(), test_security(&cfg));

    let result = tool
        .execute(json!({
            "schedule": { "kind": "cron", "expr": "*/5 * * * *" },
            "job_type": "workflow",
            "command": "echo ok"
        }))
        .await
        .unwrap();

    assert!(!result.success);
    assert_eq!(result.error.as_deref(), Some("Invalid job_type: workflow"));
    assert!(list_jobs(&cfg).unwrap().is_empty());
}

async fn wb_create(cfg: &Arc<Config>, schedule: serde_json::Value, window: bool) -> ToolResult {
    let mut args = json!({"schedule": schedule, "job_type": "agent", "prompt": "summarize"});
    if window {
        args["starts_at"] = json!("2096-01-01T00:00:00Z");
        args["ends_at"] = json!("2097-01-01T00:00:00Z");
    }
    CronAddTool::new(cfg.clone(), test_security(cfg)).execute(args).await.unwrap()
}

#[tokio::test]
async fn wb_schedule_tool_creates_single_multi_day_job() {
    let tmp = TempDir::new().unwrap();
    let cfg = test_config(&tmp).await;
    let result = wb_create(
        &cfg,
        json!({"kind":"cron","expr":"0 9 * * MON,WED,FRI","tz":"Asia/Shanghai"}),
        true,
    )
    .await;
    assert!(result.success, "{:?}", result.error);
    let jobs = list_jobs(&cfg).unwrap();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].starts_at.unwrap().to_rfc3339(), "2096-01-01T00:00:00+00:00");
    assert_eq!(jobs[0].next_run.to_rfc3339(), "2096-01-02T01:00:00+00:00");
    assert!(!jobs[0].full_access);
}

#[tokio::test]
async fn wb_schedule_tool_creates_biweekly_with_anchor() {
    let tmp = TempDir::new().unwrap();
    let cfg = test_config(&tmp).await;
    let result = wb_create(&cfg, json!({"kind":"biweekly","anchor_date":"2096-01-02","weekdays":[1,3,5],"hour":9,"minute":0,"timezone":"Asia/Shanghai"}), true).await;
    assert!(result.success, "{:?}", result.error);
    let jobs = list_jobs(&cfg).unwrap();
    assert_eq!(jobs.len(), 1);
    assert!(matches!(jobs[0].schedule, agent_cron::Schedule::Biweekly { .. }));
    assert_eq!(jobs[0].next_run.to_rfc3339(), "2096-01-02T01:00:00+00:00");
}

#[tokio::test]
async fn wb_schedule_tool_creates_leap_day_job() {
    let tmp = TempDir::new().unwrap();
    let cfg = test_config(&tmp).await;
    let result = wb_create(&cfg, json!({"kind":"cron","expr":"0 9 29 2 *","tz":"UTC"}), true).await;
    assert!(result.success, "{:?}", result.error);
    assert_eq!(list_jobs(&cfg).unwrap()[0].next_run.to_rfc3339(), "2096-02-29T09:00:00+00:00");
}

#[tokio::test]
async fn wb_schedule_tool_rejects_invalid_rules_without_creating_jobs() {
    let tmp = TempDir::new().unwrap();
    let cfg = test_config(&tmp).await;
    for schedule in [
        json!({"kind":"biweekly","weekdays":[1],"hour":9,"minute":0,"timezone":"UTC"}),
        json!({"kind":"biweekly","anchor_date":"2096-01-02","weekdays":[],"hour":9,"minute":0,"timezone":"UTC"}),
        json!({"kind":"cron","expr":"0 9 30 2 *","tz":"UTC"}),
        json!({"kind":"cron","expr":"0 9 * * *","tz":"Invalid/Zone"}),
    ] {
        let result = wb_create(&cfg, schedule, true).await;
        assert!(!result.success, "{}", result.output);
        assert!(result.error.is_some());
        assert!(list_jobs(&cfg).unwrap().is_empty());
    }
}

#[tokio::test]
async fn wb_schedule_tool_rejects_invalid_windows_atomically() {
    let tmp = TempDir::new().unwrap();
    let cfg = test_config(&tmp).await;
    let tool = CronAddTool::new(cfg.clone(), test_security(&cfg));
    for end in ["2095-01-01T00:00:00Z", "invalid", "2096-01-01T00:00:01Z"] {
        let result = tool.execute(json!({"schedule":{"kind":"cron","expr":"0 9 * * *"},"command":"echo ok","starts_at":"2096-01-01T00:00:00Z","ends_at":end})).await.unwrap();
        assert!(!result.success);
        assert!(list_jobs(&cfg).unwrap().is_empty());
    }
}

#[tokio::test]
async fn wb_schedule_tool_rejects_calendar_creation_in_read_only_mode() {
    let tmp = TempDir::new().unwrap();
    let mut cfg = (*test_config(&tmp).await).clone();
    cfg.autonomy.level = AutonomyLevel::ReadOnly;
    let cfg = Arc::new(cfg);
    let result = wb_create(&cfg, json!({"kind":"cron","expr":"0 9 * * MON,WED,FRI"}), true).await;
    assert!(!result.success);
    assert!(result.error.unwrap().contains("read-only"));
    assert!(list_jobs(&cfg).unwrap().is_empty());
}

use tool_types::ToolResult;

#[tokio::test]
async fn cron_tool_preview_and_creation_share_local_schedule_and_window() {
    let tmp = TempDir::new().unwrap();
    let cfg = test_config(&tmp).await;
    let args = json!({
        "schedule": {"kind": "at", "local_at": "2096-01-02T09:00", "timezone": "Asia/Shanghai"},
        "start_date": "2096-01-02",
        "end_date": "2096-01-02",
        "command": "echo ok",
        "delete_after_run": false,
        "delivery": {"mode": "announce", "channel": "wecom_cron", "best_effort": false}
    });
    let preview = CronPreviewTool::new(cfg.clone()).execute(args.clone()).await.unwrap();
    assert!(preview.success, "{:?}", preview.error);
    assert!(list_jobs(&cfg).unwrap().is_empty());

    let added = CronAddTool::new(cfg.clone(), test_security(&cfg)).execute(args).await.unwrap();
    assert!(added.success, "{:?}", added.error);
    let preview: serde_json::Value = serde_json::from_str(&preview.output).unwrap();
    let job: serde_json::Value = serde_json::from_str(&added.output).unwrap();
    assert_eq!(job["next_run"], preview["candidates"][0]);
    assert_eq!(job["next_run"], "2096-01-02T01:00:00Z");
    assert_eq!(job["ends_at"], "2096-01-02T16:00:00Z");
    assert_eq!(job["delete_after_run"], false);
    let stored = list_jobs(&cfg).unwrap().pop().unwrap();
    assert_eq!(stored.delivery.channel.as_deref(), Some("wecom_cron"));
    assert!(!stored.delivery.best_effort);
}

#[tokio::test]
async fn cron_tool_persists_agent_configuration_at_creation() {
    let tmp = TempDir::new().unwrap();
    let cfg = test_config(&tmp).await;
    let result = CronAddTool::new(cfg.clone(), test_security(&cfg))
        .execute(json!({
            "schedule": {"kind": "every", "every_ms": 60_000},
            "prompt": "Summarize yesterday's notes",
            "agent": "reviewer",
            "acp_agent": "codex",
            "model": "primary",
            "fallbacks": [" backup ", "backup"],
            "enabled": false,
            "wake": true
        }))
        .await
        .unwrap();
    assert!(result.success, "{:?}", result.error);
    let job = list_jobs(&cfg).unwrap().pop().unwrap();
    assert_eq!(job.agent.as_deref(), Some("reviewer"));
    assert_eq!(job.acp_agent.as_deref(), Some("codex"));
    assert_eq!(job.model.as_deref(), Some("primary"));
    assert_eq!(job.fallbacks, ["backup"]);
    assert!(!job.enabled);
    assert!(job.wake);
}

#[tokio::test]
async fn acp_native_06_tools_create_and_clear_native_options() {
    let tmp = TempDir::new().unwrap();
    let cfg = test_config(&tmp).await;
    let selection = json!({"backend":"local","values":[{"address":"model","value":"组织/模型 A"}]});
    let added = CronAddTool::new(cfg.clone(), test_security(&cfg)).execute(json!({
        "schedule":{"kind":"every","every_ms":60000},"job_type":"agent","prompt":"run",
        "acp_agent":"local","acp_model_source":"cli_local","acp_native_selection":selection
    })).await.unwrap();
    assert!(added.success, "{:?}", added.error);
    let job = list_jobs(&cfg).unwrap().remove(0);
    assert_eq!(serde_json::to_value(job.acp_native_selection).unwrap(), selection);
    let updated = CronUpdateTool::new(cfg.clone(), test_security(&cfg)).execute(json!({
        "job_id":job.id,"patch":{"acp_native_selection":null}
    })).await.unwrap();
    assert!(updated.success, "{:?}", updated.error);
    assert!(list_jobs(&cfg).unwrap()[0].acp_native_selection.is_none());
}

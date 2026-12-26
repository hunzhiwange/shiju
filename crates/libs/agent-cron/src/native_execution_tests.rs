use crate::{CronJob, Schedule, create_job, scheduler::*};
use agent_config::runtime::Config;
use agent_security::SecurityPolicy;
use anyhow::Result;
use chrono::{Duration, Utc};
use serde_json::json;
use std::sync::Mutex;
use vw_api_acp_model::{acp_model_source::AcpModelSource, native_options::AcpNativeError};
use vw_api_chat::chat::GatewayChatStreamRequest;

#[derive(Default)]
struct Recorder {
    calls: Mutex<Vec<GatewayChatStreamRequest>>,
    stale: bool,
    transient: bool,
    pending: bool,
}

#[async_trait::async_trait]
impl crate::delivery::DeliveryHost for Recorder {
    fn validate_webhook(&self, _: &str) -> Result<()> {
        unreachable!()
    }
    async fn latest_config(&self, _: &Config) -> Result<Config> {
        unreachable!()
    }
    async fn send_validated(&self, _: &Config, _: &str, _: &str, _: &str) -> Result<()> {
        unreachable!()
    }
}

#[async_trait::async_trait]
impl SchedulerHost for Recorder {
    async fn deliver_announcement(&self, _: &Config, _: &str, _: &str, _: &str) -> Result<()> {
        unreachable!()
    }
    async fn run_gateway_agent_job(
        &self,
        config: &Config,
        job: &CronJob,
        prompt: &str,
        model: Option<String>,
    ) -> Result<String> {
        let (_, request) = cron_gateway_agent_request(config, job, prompt, model)?;
        let first = {
            let mut calls = self.calls.lock().unwrap();
            calls.push(request);
            calls.len() == 1
        };
        if self.pending {
            return std::future::pending().await;
        }
        if self.stale {
            anyhow::bail!("chat.error: {}", AcpNativeError::Stale);
        }
        if first && self.transient {
            anyhow::bail!("transport unavailable");
        }
        Ok("done".into())
    }
}

fn fixture(schedule: Schedule) -> (tempfile::TempDir, Config, CronJob) {
    let dir = tempfile::tempdir().unwrap();
    let config = Config {
        workspace_dir: dir.path().to_owned(),
        config_path: dir.path().join("config.json"),
        ..Default::default()
    };
    let project = dir.path().join("project");
    std::fs::create_dir(&project).unwrap();
    let patch = serde_json::from_value(json!({
        "job_type":"agent","prompt":"run","acp_agent":"local","acp_model_source":"cli_local",
        "acp_native_selection":{"backend":"local","values":[
            {"address":"model","value":"组织/模型 A"},{"address":{"config":"fast"},"value":false}
        ]},
        "project_path":project,"reasoning_effort":"high","tool_ids":["read"]
    }))
    .unwrap();
    let job = create_job(&config, schedule, patch).unwrap();
    (dir, config, job)
}

#[tokio::test]
async fn acp_native_12_schedule_and_manual_share_persisted_first_turn() {
    for schedule in [
        Schedule::Every { every_ms: 60000 },
        Schedule::At { at: Utc::now() + Duration::minutes(5) },
    ] {
        let (_dir, config, job) = fixture(schedule);
        let host = Recorder::default();
        let security = SecurityPolicy::from_config(&config.autonomy, &config.workspace_dir);
        assert!(execute_job_now(&host, &config, &job).await.0);
        let due = crate::due_jobs(&config, job.next_run).unwrap().remove(0);
        assert!(execute_and_persist_job(&host, &config, &security, &due, "cron-native").await.1);
        let calls = host.calls.lock().unwrap();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0], calls[1]);
        let request = &calls[0];
        assert_eq!(request.acp_native_selection().unwrap(), Some(job.acp_native_selection));
        assert_eq!(request.acp_model_source, AcpModelSource::CliLocal);
        assert_eq!(request.agent.as_deref(), Some("acp-local"));
        assert_eq!(request.allowed_tools, job.tool_ids);
        assert!(request.model.is_none() && request.reasoning_effort.is_none());
        let options = request.options.as_ref().unwrap();
        assert_eq!(options["cwd"], job.project_path.unwrap());
        assert_eq!(options["acp_non_interactive_permissions"], "deny");
        assert_eq!(options["acp_permission_mode"], "approve-reads");
        assert_eq!(options["acp_close_client_after_request"], true);
        assert_eq!(options["acp_force_new_session"], true);
        assert_eq!(crate::get_job(&config, &job.id).is_err(), job.delete_after_run);
    }
}

#[tokio::test]
async fn acp_native_12_retry_replays_native_and_explicit_fallback_is_independent() {
    let (_dir, config, mut job) = fixture(Schedule::Every { every_ms: 60000 });
    job.model = Some("obsolete".into());
    for fallback in [false, true] {
        if fallback {
            job.fallbacks.push("provider/backup".into());
        }
        let host = Recorder { transient: true, ..Default::default() };
        assert!(execute_job_now(&host, &config, &job).await.0);
        let calls = host.calls.lock().unwrap();
        assert_eq!(calls.len(), 2);
        assert_eq!(
            calls[0].acp_native_selection().unwrap(),
            Some(job.acp_native_selection.clone())
        );
        if fallback {
            assert_eq!(calls[1].acp_model_source, AcpModelSource::SessionModel);
            assert_eq!(calls[1].model.as_deref(), Some("provider/backup"));
            assert_eq!(calls[1].acp_native_selection().unwrap(), None);
            assert_eq!(calls[1].reasoning_effort, job.reasoning_effort);
        } else {
            assert_eq!(calls[0], calls[1]);
        }
    }
}

#[tokio::test]
async fn acp_native_12_stale_records_failure_without_switching_source() {
    let (_dir, config, job) = fixture(Schedule::Every { every_ms: 60000 });
    let job = crate::update_job(
        &config,
        &job.id,
        crate::CronJobPatch {
            fallbacks: Some(vec!["provider/backup".into()]),
            ..Default::default()
        },
    )
    .unwrap();
    let host = Recorder { stale: true, ..Default::default() };
    let security = SecurityPolicy::from_config(&config.autonomy, &config.workspace_dir);
    let (_, ok, output) =
        execute_and_persist_job(&host, &config, &security, &job, "cron-stale").await;
    assert!(!ok && output.contains("reselect"));
    assert_eq!(host.calls.lock().unwrap().len(), 1);
    let run = crate::list_runs(&config, &job.id, 1).unwrap().remove(0);
    assert_eq!(run.status, "error");
    assert_eq!(run.output.as_deref(), Some(output.as_str()));
}

#[tokio::test]
async fn acp_native_12_cancellation_expiry_and_shell_do_not_restart_acp() {
    let (_dir, config, mut job) = fixture(Schedule::Every { every_ms: 60000 });
    let host = Recorder { pending: true, ..Default::default() };
    let security = SecurityPolicy::from_config(&config.autonomy, &config.workspace_dir);
    {
        let mut run =
            Box::pin(execute_and_persist_job(&host, &config, &security, &job, "cron-drop"));
        assert!(futures_util::poll!(run.as_mut()).is_pending());
        assert_eq!(crate::active_runs::snapshot(&config).len(), 1);
    }
    assert!(crate::active_runs::snapshot(&config).is_empty());
    assert!(crate::list_runs(&config, &job.id, 1).unwrap().is_empty());
    let host = Recorder { calls: host.calls, ..Default::default() };
    job.ends_at = Some(Utc::now() - Duration::minutes(1));
    assert!(!execute_job_now(&host, &config, &job).await.0);
    let shell = crate::add_shell_job(&config, None, Schedule::Every { every_ms: 60000 }, "echo ok")
        .unwrap();
    assert!(execute_job_now(&host, &config, &shell).await.0);
    assert_eq!(host.calls.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn acp_native_12_invalid_binding_stops_before_gateway_or_fallback() {
    let (_dir, config, mut job) = fixture(Schedule::Every { every_ms: 60000 });
    job.acp_agent = Some("changed".into());
    job.fallbacks.push("provider/backup".into());
    let host = Recorder::default();
    let (ok, output) = execute_job_now(&host, &config, &job).await;
    assert!(!ok && output.contains("reselect"));
    assert!(host.calls.lock().unwrap().is_empty());
}

use agent_security::{AutonomyLevel, SecurityPolicy};
use super::{
    CronJob, CronJobPatch, DeliveryConfig, JobType, Schedule, due_jobs, next_run_for_schedule,
    record_last_run, record_run, remove_job, reschedule_after_run, update_job,
};
use agent_config::runtime::Config;
use anyhow::Result;
use vw_api_acp_model::acp_model_source::AcpModelSource;
#[cfg(not(target_arch = "wasm32"))]
use vw_api_acp_model::native_options::AcpNativeError;
use chrono::{DateTime, Utc};
use futures_util::{StreamExt, stream};
use serde_json::json;
#[cfg(not(target_arch = "wasm32"))]
use std::process::Stdio;
use std::sync::{Arc, OnceLock};
#[cfg(not(target_arch = "wasm32"))]
use tokio::process::Command;
use tokio::time::{self, Duration};

const POLL_INTERVAL: Duration = Duration::from_secs(60);
const JOB_RETRIES: u32 = 3;
const NATIVE_SELECTION_FAILED: &str =
    "agent job failed: cannot confirm ACP native options; reselect them for the current account";

const SHELL_JOB_TIMEOUT_SECS: u64 = 120;

const SCHEDULER_COMPONENT: &str = "scheduler";

const CRON_AUTOMATION_SYSTEM_PROMPT: &str =
    "我是自动化脚本，无法回答你的问题，你可以自己作出你认为最好的决定。";

use crate::execution::{
    agent_model_candidates, effective_job_config, effective_job_type, invalid_job_payload,
    normalize_agent_job_success_output,
};

static SCHEDULER_REFRESH: OnceLock<tokio::sync::Notify> = OnceLock::new();

fn scheduler_refresh() -> &'static tokio::sync::Notify {
    SCHEDULER_REFRESH.get_or_init(tokio::sync::Notify::new)
}

pub fn notify_schedule_changed() {
    scheduler_refresh().notify_one();
}

pub async fn wait_for_schedule_scan(interval: &mut time::Interval) {
    tokio::select! {
        _ = interval.tick() => {}
        _ = scheduler_refresh().notified() => {}
    }
}

pub async fn run(host: &dyn SchedulerHost, config: Config) -> Result<()> {
    let mut interval = time::interval(POLL_INTERVAL);
    interval.set_missed_tick_behavior(time::MissedTickBehavior::Skip);
    let security = Arc::new(SecurityPolicy::from_configs(
        &config.autonomy,
        &config.security,
        &config.workspace_dir,
    ));

    agent_health::mark_component_ok(SCHEDULER_COMPONENT);

    loop {
        wait_for_schedule_scan(&mut interval).await;
        agent_health::mark_component_ok(SCHEDULER_COMPONENT);

        let jobs = match due_jobs(&config, Utc::now()) {
            Ok(jobs) => jobs,
            Err(e) => {
                agent_health::mark_component_error(SCHEDULER_COMPONENT, e.to_string());
                tracing::warn!("Scheduler query failed: {e}");
                continue;
            }
        };

        process_due_jobs(host, &config, &security, jobs, SCHEDULER_COMPONENT).await;
    }
}

pub async fn execute_job_now(host: &dyn SchedulerHost, config: &Config, job: &CronJob) -> (bool, String) {
    if let Some(error) = job.window_error(Utc::now()) {
        return (false, error.to_string());
    }
    let security =
        SecurityPolicy::from_configs(&config.autonomy, &config.security, &config.workspace_dir);
    let (success, output) = execute_job_with_retry(host, config, &security, job).await;
    if job.delivery.channel.as_deref().is_some_and(super::delivery::is_wecom) {
        super::delivery::apply_result(host, config, job, success, &output).await
    } else {
        (success, output)
    }
}

pub async fn execute_job_with_retry(host: &dyn SchedulerHost,
    config: &Config,
    security: &SecurityPolicy,
    job: &CronJob,
) -> (bool, String) {
    let run_config = effective_job_config(config, job);
    let run_security;
    let security = if run_config.workspace_dir != config.workspace_dir {
        run_security = SecurityPolicy::from_configs(
            &run_config.autonomy,
            &run_config.security,
            &run_config.workspace_dir,
        );
        &run_security
    } else {
        security
    };

    let mut last_output = String::new();
    let mut backoff_ms = 500_u64;

    for attempt in 0..=JOB_RETRIES {
        if let Some(error) = job.window_error(Utc::now()) {
            return (false, error.to_string());
        }
        let (success, output) = match effective_job_type(job) {
            JobType::Shell => run_job_command(&run_config, security, job).await,
            JobType::Agent => run_agent_job(host, &run_config, security, job).await,
        };
        last_output = output;

        if success {
            return (true, last_output);
        }

        if last_output.starts_with("blocked by security policy:")
            || last_output == NATIVE_SELECTION_FAILED
        {
            return (false, last_output);
        }

        if attempt < JOB_RETRIES {
            let jitter_ms = u64::from(Utc::now().timestamp_subsec_millis() % 250);
            time::sleep(Duration::from_millis(backoff_ms + jitter_ms)).await;
            backoff_ms = (backoff_ms.saturating_mul(2)).min(30_000);
        }
    }

    (false, last_output)
}

pub fn disable_invalid_job(config: &Config, job: &CronJob, output: &str, timestamp: DateTime<Utc>) {
    if let Err(err) = record_run(config, &job.id, timestamp, timestamp, "error", Some(output), 0) {
        tracing::warn!("Failed to record invalid cron job run: {err}");
    }
    if let Err(err) = record_last_run(config, &job.id, timestamp, false, output) {
        tracing::warn!("Failed to record invalid cron job status: {err}");
    }
    if let Err(err) = update_job(
        config,
        &job.id,
        CronJobPatch { enabled: Some(false), ..CronJobPatch::default() },
    ) {
        tracing::warn!("Failed to disable invalid cron job: {err}");
    }
}

pub async fn process_due_jobs(host: &dyn SchedulerHost,
    config: &Config,
    security: &Arc<SecurityPolicy>,
    jobs: Vec<CronJob>,
    component: &str,
) {
    agent_health::mark_component_ok(component);

    let max_concurrent = config.scheduler.max_concurrent.max(1);
    let mut in_flight =
        stream::iter(
            jobs.into_iter().map(|job| {
                let config = config.clone();
                let security = Arc::clone(security);
                let component = component.to_owned();
                async move {
                    execute_and_persist_job(host, &config, security.as_ref(), &job, &component).await
                }
            }),
        )
        .buffer_unordered(max_concurrent);

    while let Some((job_id, success, output)) = in_flight.next().await {
        if !success {
            tracing::warn!("Scheduler job '{job_id}' failed: {output}");
        }
    }
}

pub async fn execute_and_persist_job(host: &dyn SchedulerHost,
    config: &Config,
    security: &SecurityPolicy,
    job: &CronJob,
    component: &str,
) -> (String, bool, String) {
    let current = match super::get_job(config, &job.id) {
        Ok(current) => current,
        Err(error) => return (job.id.clone(), false, format!("Failed to load cron job: {error}")),
    };
    let job = &current;
    if let Some(error) = job.window_error(Utc::now()) {
        if job.ends_at.is_some_and(|end| Utc::now() >= end) {
            let _ = update_job(
                config,
                &job.id,
                CronJobPatch { enabled: Some(false), ..Default::default() },
            );
        }
        return (job.id.clone(), false, error.to_string());
    }
    if !job.enabled {
        return (job.id.clone(), false, "Cron job is disabled".to_string());
    }
    agent_health::mark_component_ok(component);
    if let Some(output) = invalid_job_payload(job) {
        disable_invalid_job(config, job, &output, Utc::now());
        return (job.id.clone(), false, output);
    }
    warn_if_high_frequency_agent_job(job);

    let started_at = Utc::now();
    let _active_run = super::active_runs::register(config, job, started_at);
    let (success, output) = execute_job_with_retry(host, config, security, job).await;
    let finished_at = Utc::now();
    let success = persist_job_result(host, config, job, success, &output, started_at, finished_at).await;

    (job.id.clone(), success, output)
}

pub async fn run_agent_job(host: &dyn SchedulerHost,
    config: &Config,
    security: &SecurityPolicy,
    job: &CronJob,
) -> (bool, String) {
    if !job.full_access {
        if !security.can_act() {
            return (false, "blocked by security policy: autonomy is read-only".to_string());
        }

    }

    let run_config = if job.full_access { cron_full_access_config(config) } else { config.clone() };
    let name = job.name.clone().unwrap_or_else(|| "cron-job".to_string());
    let prompt = job.prompt.clone().unwrap_or_default();
    let prefixed_prompt = cron_agent_prompt(job, &name, &prompt);
    // A saved client model must never override the native first attempt.
    let primary_model = if job.acp_model_source == Some(AcpModelSource::CliLocal)
        || job.acp_native_selection.is_some()
    {
        None
    } else {
        job.model.clone()
    };

    let delegate_agent_key = job.agent.as_deref().map(str::trim).filter(|value| !value.is_empty());
    if let Some(agent_key) = delegate_agent_key {
        let Some(agent_config) = run_config.agents.get(agent_key) else {
            return (false, format!("agent job failed: delegate agent '{agent_key}' not found"));
        };
        if !agent_config.enabled {
            return (false, format!("agent job failed: delegate agent '{agent_key}' is disabled"));
        }
    }

    let model_candidates = agent_model_candidates(primary_model, &job.fallbacks);

    let mut last_error = None;
    for model_override in model_candidates {
        let native = model_override.is_none() && job.acp_native_selection.is_some();
        let run_result: anyhow::Result<String> = {
            #[cfg(not(target_arch = "wasm32"))]
            {
                host.run_gateway_agent_job(&run_config, job, &prefixed_prompt, model_override).await
            }
            #[cfg(target_arch = "wasm32")]
            {
                let _ = model_override;
                if native {
                    return (false, NATIVE_SELECTION_FAILED.to_owned());
                }
                Ok("agent job executed".to_string())
            }
        };

        match run_result {
            Ok(output) => {
                return (true, normalize_agent_job_success_output(&output));
            }
            Err(err) if native && crate::execution::native_selection_error(&err) => {
                return (false, NATIVE_SELECTION_FAILED.to_owned());
            }
            Err(err) => {
                last_error = Some(err);
                continue;
            }
        }
    }

    let run_result: anyhow::Result<()> = match last_error {
        Some(err) => Err(err),
        None => Ok(()),
    };

    match run_result {
        Ok(_) => (true, "agent job executed".to_string()),
        Err(e) => (false, format!("agent job failed: {e}")),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn cron_gateway_agent_request(
    config: &Config,
    job: &CronJob,
    prompt: &str,
    model_override: Option<String>,
) -> Result<(String, vw_api_chat::chat::GatewayChatStreamRequest)> {
    let agent = job
        .agent
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let acp_agent = job
        .acp_agent
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let session_id = format!("cron-{}", job.id);

    let options = cron_gateway_options(config, job, acp_agent.as_deref());
    let agent = agent
        .or_else(|| acp_agent.as_deref().map(|backend| format!("acp-{backend}")))
        .unwrap_or_else(|| "main".into());

    let native = job.acp_native_selection.as_ref().filter(|_| model_override.is_none());
    if let Some(selection) = native {
        job.acp_model_source.unwrap_or_default()
            .validate_native(acp_agent.as_deref().unwrap_or_default(), selection)?;
    }
    let mut request = vw_api_chat::chat::GatewayChatStreamRequest {
        acp_model_source: if model_override.is_some() {
            AcpModelSource::SessionModel
        } else {
            job.acp_model_source.unwrap_or_default()
        },
        session_id: Some(session_id.clone().into()),
        messages: vec![json!({ "role": "user", "content": prompt })],
        system: None,
        model: model_override,
        reasoning_effort: job.reasoning_effort,
        agent: Some(agent),
        allowed_tools: job.tool_ids.clone(),
        acp_allowed_tools: None,
        options: (!options.is_empty()).then_some(serde_json::Value::Object(options)),
    };

    if let Some(selection) = native {
        request.reasoning_effort = None;
        request.set_acp_native_selection(Some(selection)).map_err(|_| AcpNativeError::Rejected)?;
    } else if acp_agent.is_some() && request.acp_model_source == AcpModelSource::CliLocal
        && request.reasoning_effort.is_none()
    {
        // Each run uses a fresh peer but shares the job's logical session. A
        // cleared job must not inherit an earlier run's explicit selection.
        request.set_acp_native_selection(None).map_err(|_| AcpNativeError::Rejected)?;
    }
    Ok((session_id, request))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn cron_gateway_options(
    config: &Config,
    job: &CronJob,
    acp_agent: Option<&str>,
) -> serde_json::Map<String, serde_json::Value> {
    let mut options = serde_json::Map::new();
    options.insert("full_access".to_string(), serde_json::Value::Bool(job.full_access));
    if acp_agent.is_some() {
        options.insert("acp_non_interactive_permissions".to_string(), json!("deny"));
        options.insert("acp_force_new_session".to_string(), serde_json::Value::Bool(true));
        options.insert("acp_close_client_after_request".to_string(), serde_json::Value::Bool(true));
        options.insert(
            "cwd".to_string(),
            serde_json::Value::String(config.workspace_dir.to_string_lossy().to_string()),
        );
        options.insert(
            "acp_permission_mode".to_string(),
            serde_json::Value::String(
                if job.full_access { "approve-all" } else { "approve-reads" }.to_string(),
            ),
        );
    }
    options
}

pub fn cron_agent_prompt(job: &CronJob, name: &str, prompt: &str) -> String {
    if job.full_access {
        format!("[cron:{} {name}]\n{CRON_AUTOMATION_SYSTEM_PROMPT}\n\n{prompt}", job.id)
    } else {
        format!("[cron:{} {name}] {prompt}", job.id)
    }
}

pub fn cron_full_access_config(config: &Config) -> Config {
    let mut run_config = config.clone();
    run_config.autonomy.level = AutonomyLevel::Full;
    run_config.autonomy.workspace_only = false;
    run_config.autonomy.allowed_commands = vec!["*".to_string()];
    run_config.autonomy.forbidden_paths.clear();
    run_config.autonomy.require_approval_for_medium_risk = false;
    run_config.autonomy.block_high_risk_commands = false;
    run_config.autonomy.auto_approve = vec!["*".to_string()];
    run_config.autonomy.always_ask.clear();
    run_config.autonomy.allowed_roots = vec!["/".to_string()];
    run_config.autonomy.allow_unsafe_shell_patterns = true;
    run_config
}

pub async fn persist_job_result(host: &dyn SchedulerHost,
    config: &Config,
    job: &CronJob,
    success: bool,
    output: &str,
    started_at: DateTime<Utc>,
    finished_at: DateTime<Utc>,
) -> bool {
    let duration_ms = (finished_at - started_at).num_milliseconds();

    let (success, recorded_output) =
        super::delivery::apply_result(host, config, job, success, output).await;

    let _ = record_run(
        config,
        &job.id,
        started_at,
        finished_at,
        if success { "ok" } else { "error" },
        Some(&recorded_output),
        duration_ms,
    );

    if is_one_shot_auto_delete(job) {
        if success {
            if let Err(e) = remove_job(config, &job.id) {
                tracing::warn!("Failed to remove one-shot cron job after success: {e}");
            }
        } else {
            let _ = record_last_run(config, &job.id, finished_at, false, &recorded_output);
            if let Err(e) = update_job(
                config,
                &job.id,
                CronJobPatch { enabled: Some(false), ..CronJobPatch::default() },
            ) {
                tracing::warn!("Failed to disable failed one-shot cron job: {e}");
            }
        }
        return success;
    }

    if let Err(e) = reschedule_after_run(config, job, success, &recorded_output) {
        tracing::warn!("Failed to persist scheduler run result: {e}");
    }

    success
}

pub fn is_one_shot_auto_delete(job: &CronJob) -> bool {
    job.delete_after_run && matches!(job.schedule, Schedule::At { .. })
}

pub fn warn_if_high_frequency_agent_job(job: &CronJob) {
    if is_high_frequency_agent_job(job) {
        tracing::warn!(
            "Cron agent job '{}' is scheduled more frequently than every 5 minutes",
            job.id
        );
    }
}

pub fn is_high_frequency_agent_job(job: &CronJob) -> bool {
    if !matches!(effective_job_type(job), JobType::Agent) {
        return false;
    }

    match &job.schedule {
        Schedule::Every { every_ms } => *every_ms < 5 * 60 * 1000,
        Schedule::Cron { .. } => {
            let now = Utc::now();
            match next_run_for_schedule(&job.schedule, now) {
                Ok(first) => match next_run_for_schedule(&job.schedule, first) {
                    Ok(second) => second - first < chrono::Duration::minutes(5),
                    Err(_) => false,
                },
                _ => false,
            }
        }
        Schedule::At { .. } | Schedule::Biweekly { .. } => false,
    }
}

pub async fn deliver_if_configured(host: &dyn SchedulerHost,
    config: &Config,
    job: &CronJob,
    output: &str,
) -> Result<()> {
    let delivery: &DeliveryConfig = &job.delivery;
    if !delivery.mode.eq_ignore_ascii_case("announce") {
        return Ok(());
    }

    let channel = delivery
        .channel
        .as_deref()
        .ok_or_else(|| anyhow::anyhow!("delivery.channel is required for announce mode"))?;
    let target = if channel.eq_ignore_ascii_case("wecom_cron") {
        delivery.to.as_deref().unwrap_or_default()
    } else {
        delivery
            .to
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("delivery.to is required for announce mode"))?
    };

    host.deliver_announcement(config, channel, target, output).await
}

pub async fn run_job_command(
    config: &Config,
    security: &SecurityPolicy,
    job: &CronJob,
) -> (bool, String) {
    run_job_command_with_timeout(config, security, job, Duration::from_secs(SHELL_JOB_TIMEOUT_SECS))
        .await
}

#[cfg(target_arch = "wasm32")]
pub async fn run_job_command_with_timeout(
    _config: &Config,
    _security: &SecurityPolicy,
    _job: &CronJob,
    _timeout: Duration,
) -> (bool, String) {
    (false, "Shell commands not supported on WASM".to_string())
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn run_job_command_with_timeout(
    config: &Config,
    security: &SecurityPolicy,
    job: &CronJob,
    timeout: Duration,
) -> (bool, String) {
    let effective_command = security.apply_shell_redirect_policy(&job.command);

    if !security.can_act() {
        return (false, "blocked by security policy: autonomy is read-only".to_string());
    }

    if !security.is_command_allowed(&effective_command) {
        return (
            false,
            format!("blocked by security policy: command not allowed: {}", job.command),
        );
    }

    if let Some(path) = security.forbidden_path_argument(&effective_command) {
        return (false, format!("blocked by security policy: forbidden path argument: {path}"));
    }

    let child = match Command::new("sh")
        .arg("-lc")
        .arg(&effective_command)
        .current_dir(&config.workspace_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
    {
        Ok(child) => child,
        Err(e) => return (false, format!("spawn error: {e}")),
    };

    match time::timeout(timeout, child.wait_with_output()).await {
        Ok(Ok(output)) => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            let combined = format!(
                "status={}\nstdout:\n{}\nstderr:\n{}",
                output.status,
                stdout.trim(),
                stderr.trim()
            );
            (output.status.success(), combined)
        }
        Ok(Err(e)) => (false, format!("spawn error: {e}")),
        Err(_) => (false, format!("job timed out after {}s", timeout.as_secs_f64())),
    }
}

#[async_trait::async_trait]
pub trait SchedulerHost: crate::delivery::DeliveryHost {
    #[cfg(not(target_arch = "wasm32"))]
    async fn run_gateway_agent_job(&self, config: &Config, job: &CronJob, prompt: &str, model_override: Option<String>) -> Result<String>;
    async fn deliver_announcement(&self, config: &Config, channel: &str, target: &str, output: &str) -> Result<()>;
}

#[cfg(not(target_arch = "wasm32"))]
pub fn format_gateway_agent_output(
    session_id: &str,
    collected: &session_port::chat_stream::GatewayChatStreamCollected,
) -> String {
    let mut output = collected.output.trim().to_string();
    if output.is_empty() {
        output = "agent job executed".to_string();
    }
    if let Some(message_id) = collected.message_id.as_deref() {
        output.push_str(&format!("\n[session:{session_id} message:{message_id}]"));
    } else if let Some(parent_message_id) = collected.parent_message_id.as_deref() {
        output.push_str(&format!("\n[session:{session_id} parent:{parent_message_id}]"));
    } else {
        output.push_str(&format!("\n[session:{session_id}]"));
    }
    output
}

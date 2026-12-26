use super::{
    CronJob, CronJobPatch, CronRun, DeliveryConfig, JobType, Schedule, SessionTarget,
    normalize_fallbacks, schedule_cron_expression, validate_schedule,
};
use agent_config::runtime::Config;
use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
#[cfg(not(target_arch = "wasm32"))]
use rusqlite::types::{FromSqlResult, ValueRef};
#[cfg(not(target_arch = "wasm32"))]
use rusqlite::{Connection, params};
use uuid::Uuid;
#[cfg(not(target_arch = "wasm32"))]
use vw_api_acp_model::{
    acp_model_source::AcpModelSource,
    native_options::{AcpNativeError, AcpNativeSelection},
};

#[cfg(not(target_arch = "wasm32"))]
fn validate_native_selection(
    kind: &JobType,
    source: Option<AcpModelSource>,
    backend: Option<&str>,
    selection: Option<&AcpNativeSelection>,
) -> Result<()> {
    if let Some(selection) = selection {
        if *kind != JobType::Agent {
            return Err(AcpNativeError::SourceMismatch.into());
        }
        source.unwrap_or_default().validate_native(backend.unwrap_or_default().trim(), selection)?;
    }
    Ok(())
}

pub const MAX_CRON_OUTPUT_BYTES: usize = 16 * 1024;
pub const TRUNCATED_OUTPUT_MARKER: &str = "\n...[truncated]";

#[cfg(not(target_arch = "wasm32"))]
impl rusqlite::types::FromSql for JobType {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let text = value.as_str()?;
        JobType::try_from(text).map_err(|e| rusqlite::types::FromSqlError::Other(e.into()))
    }
}

pub fn add_shell_job(
    config: &Config,
    name: Option<String>,
    schedule: Schedule,
    command: &str,
) -> Result<CronJob> {
    add_shell_job_with_window(config, name, schedule, command, None, None)
}

#[allow(clippy::too_many_arguments)]
pub fn add_agent_job(
    config: &Config,
    name: Option<String>,
    schedule: Schedule,
    prompt: &str,
    session_target: SessionTarget,
    model: Option<String>,
    delivery: Option<DeliveryConfig>,
    delete_after_run: bool,
) -> Result<CronJob> {
    add_agent_job_with_window(
        config,
        name,
        schedule,
        prompt,
        session_target,
        model,
        delivery,
        delete_after_run,
        None,
        None,
    )
}

pub fn add_job(config: &Config, expression: &str, command: &str) -> Result<CronJob> {
    let schedule = Schedule::Cron { expr: expression.to_string(), tz: None };
    add_shell_job(config, None, schedule, command)
}

pub fn add_shell_job_with_window(
    config: &Config,
    name: Option<String>,
    schedule: Schedule,
    command: &str,
    starts_at: Option<DateTime<Utc>>,
    ends_at: Option<DateTime<Utc>>,
) -> Result<CronJob> {
    add_shell_job_with_scope(config, name, schedule, command, starts_at, ends_at, None, false)
}

#[allow(clippy::too_many_arguments)]
pub fn add_shell_job_with_scope(
    config: &Config,
    name: Option<String>,
    schedule: Schedule,
    command: &str,
    starts_at: Option<DateTime<Utc>>,
    ends_at: Option<DateTime<Utc>>,
    project_path: Option<&str>,
    full_access: bool,
) -> Result<CronJob> {
    create_job(config, schedule, CronJobPatch {
        name,
        command: Some(command.to_owned()),
        starts_at: starts_at.map(Some),
        ends_at: ends_at.map(Some),
        project_path: project_path.map(str::to_owned),
        full_access: Some(full_access),
        ..Default::default()
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn add_shell_job_with_delivery(
    config: &Config,
    name: Option<String>,
    schedule: Schedule,
    command: &str,
    starts_at: Option<DateTime<Utc>>,
    ends_at: Option<DateTime<Utc>>,
    delivery: DeliveryConfig,
) -> Result<CronJob> {
    create_job(config, schedule, CronJobPatch {
        name,
        command: Some(command.to_owned()),
        starts_at: starts_at.map(Some),
        ends_at: ends_at.map(Some),
        delivery: Some(delivery),
        ..Default::default()
    })
}

#[allow(clippy::too_many_arguments)]
pub fn add_agent_job_with_window(
    config: &Config,
    name: Option<String>,
    schedule: Schedule,
    prompt: &str,
    session_target: SessionTarget,
    model: Option<String>,
    delivery: Option<DeliveryConfig>,
    delete_after_run: bool,
    starts_at: Option<DateTime<Utc>>,
    ends_at: Option<DateTime<Utc>>,
) -> Result<CronJob> {
    add_agent_job_with_scope(
        config, name, schedule, prompt, session_target, model, delivery, delete_after_run,
        starts_at, ends_at, None, false,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn add_agent_job_with_scope(
    config: &Config,
    name: Option<String>,
    schedule: Schedule,
    prompt: &str,
    session_target: SessionTarget,
    model: Option<String>,
    delivery: Option<DeliveryConfig>,
    delete_after_run: bool,
    starts_at: Option<DateTime<Utc>>,
    ends_at: Option<DateTime<Utc>>,
    project_path: Option<&str>,
    full_access: bool,
) -> Result<CronJob> {
    create_job(config, schedule, CronJobPatch {
        name,
        job_type: Some(JobType::Agent),
        prompt: Some(prompt.to_owned()),
        session_target: Some(session_target),
        model,
        delivery,
        delete_after_run: Some(delete_after_run),
        starts_at: starts_at.map(Some),
        ends_at: ends_at.map(Some),
        project_path: project_path.map(str::to_owned),
        full_access: Some(full_access),
        ..Default::default()
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn create_job(config: &Config, schedule: Schedule, options: CronJobPatch) -> Result<CronJob> {
    let now = Utc::now();
    let starts_at = options.starts_at.flatten();
    let ends_at = options.ends_at.flatten();
    validate_schedule(&schedule, now)?;
    let next_run = next_run_in_window(&schedule, starts_at, ends_at, now)?
        .context("No occurrence within execution window")?;
    let delivery = options.delivery.unwrap_or_default();
    super::delivery::validate_stored_target(&delivery)?;
    let delete_after_run = options.delete_after_run.unwrap_or(matches!(schedule, Schedule::At { .. }));
    let job_type = options.job_type.unwrap_or_default();
    let reasoning_effort = options.reasoning_effort.flatten().filter(|_| job_type == JobType::Agent);
    let acp_model_source = options.acp_model_source.flatten().filter(|_| job_type == JobType::Agent);
    let acp_native_selection = options.acp_native_selection.flatten();
    validate_native_selection(
        &job_type, acp_model_source, options.acp_agent.as_deref(), acp_native_selection.as_ref(),
    )?;
    let tool_ids = options.tool_ids.flatten().filter(|_| job_type == JobType::Agent);
    let job_type: &str = job_type.into();
    let id = Uuid::new_v4().to_string();

    let job = with_connection(config, |conn| {
        let tx = conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO cron_jobs (
                id, expression, command, schedule, job_type, prompt, name, session_target, model,
                enabled, delivery, delete_after_run, created_at, next_run, agent, acp_agent,
                project_path, wake, fallbacks, full_access, starts_at, ends_at, reasoning_effort, acp_model_source, tool_ids, acp_native_selection
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15,
                       ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26)",
            params![
                id,
                schedule_cron_expression(&schedule).unwrap_or_default(),
                options.command.unwrap_or_default(),
                serde_json::to_string(&schedule)?,
                job_type,
                options.prompt,
                options.name,
                options.session_target.unwrap_or_default().as_str(),
                options.model,
                options.enabled.unwrap_or(true),
                serde_json::to_string(&delivery)?,
                delete_after_run,
                now.to_rfc3339(),
                next_run.to_rfc3339(),
                options.agent,
                options.acp_agent,
                options.project_path,
                options.wake.unwrap_or(false),
                serde_json::to_string(&normalize_fallbacks(options.fallbacks.unwrap_or_default()))?,
                options.full_access.unwrap_or(false),
                starts_at.map(|at| at.to_rfc3339()),
                ends_at.map(|at| at.to_rfc3339()),
                reasoning_effort.map(|value| serde_json::to_string(&value)).transpose()?,
                acp_model_source.map(|value| serde_json::to_string(&value)).transpose()?,
                tool_ids.map(|value| serde_json::to_string(&value)).transpose()?,
                acp_native_selection.as_ref().map(serde_json::to_string).transpose()?,
            ],
        )
        .context("Failed to insert cron job")?;
        let job = read_job(&tx, &id)?;
        tx.commit().context("Failed to commit cron job")?;
        Ok(job)
    })?;
    super::scheduler::notify_schedule_changed();
    Ok(job)
}

#[cfg(target_arch = "wasm32")]
pub fn create_job(_config: &Config, _schedule: Schedule, _options: CronJobPatch) -> Result<CronJob> {
    anyhow::bail!("Cron jobs are not supported on WASM")
}

#[cfg(not(target_arch = "wasm32"))]
pub fn list_jobs(config: &Config) -> Result<Vec<CronJob>> {
    with_connection(config, |conn| {
        let mut stmt = conn.prepare(
            "SELECT id, expression, command, schedule, job_type, prompt, name, session_target, model,
                    enabled, delivery, delete_after_run, created_at, next_run, last_run, last_status, last_output,
                    agent, acp_agent, project_path, wake, fallbacks, full_access, starts_at, ends_at,
                    reasoning_effort, acp_model_source, tool_ids, acp_native_selection
             FROM cron_jobs ORDER BY next_run ASC",
        )?;

        let rows = stmt.query_map([], map_cron_job_row)?;

        let mut jobs = Vec::new();
        for row in rows {
            jobs.push(row?);
        }
        Ok(jobs)
    })
}

#[cfg(target_arch = "wasm32")]
pub fn list_jobs(_config: &Config) -> Result<Vec<CronJob>> {
    Ok(Vec::new())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn get_job(config: &Config, job_id: &str) -> Result<CronJob> {
    with_connection(config, |conn| read_job(conn, job_id))
}

#[cfg(not(target_arch = "wasm32"))]
fn read_job(conn: &Connection, job_id: &str) -> Result<CronJob> {
    let mut stmt = conn.prepare(
        "SELECT id, expression, command, schedule, job_type, prompt, name, session_target, model,
                enabled, delivery, delete_after_run, created_at, next_run, last_run, last_status, last_output,
                agent, acp_agent, project_path, wake, fallbacks, full_access, starts_at, ends_at,
                reasoning_effort, acp_model_source, tool_ids, acp_native_selection
         FROM cron_jobs WHERE id = ?1",
    )?;

    let mut rows = stmt.query(params![job_id])?;
    if let Some(row) = rows.next()? {
        map_cron_job_row(row).map_err(Into::into)
    } else {
        anyhow::bail!("Cron job '{job_id}' not found")
    }
}

#[cfg(target_arch = "wasm32")]
pub fn get_job(_config: &Config, job_id: &str) -> Result<CronJob> {
    anyhow::bail!("Cron job '{job_id}' not found (WASM)")
}

#[cfg(not(target_arch = "wasm32"))]
pub fn remove_job(config: &Config, id: &str) -> Result<()> {
    let changed = with_connection(config, |conn| {
        conn.execute("DELETE FROM cron_jobs WHERE id = ?1", params![id])
            .context("Failed to delete cron job")
    })?;

    if changed == 0 {
        anyhow::bail!("Cron job '{id}' not found");
    }

    println!("✅ Removed cron job {id}");
    super::scheduler::notify_schedule_changed();
    Ok(())
}

#[cfg(target_arch = "wasm32")]
pub fn remove_job(_config: &Config, _id: &str) -> Result<()> {
    anyhow::bail!("Cron jobs are not supported on WASM")
}

#[cfg(not(target_arch = "wasm32"))]
pub fn due_jobs(config: &Config, now: DateTime<Utc>) -> Result<Vec<CronJob>> {
    let limit = config.scheduler.max_tasks.max(1);
    with_connection(config, |conn| {
        let mut stmt = conn.prepare(
            "SELECT id, expression, command, schedule, job_type, prompt, name, session_target, model,
                    enabled, delivery, delete_after_run, created_at, next_run, last_run, last_status, last_output,
                    agent, acp_agent, project_path, wake, fallbacks, full_access, starts_at, ends_at,
                    reasoning_effort, acp_model_source, tool_ids, acp_native_selection
             FROM cron_jobs WHERE enabled = 1 ORDER BY next_run ASC",
        )?;
        let rows = stmt.query_map([], map_cron_job_row)?;
        let mut jobs = Vec::new();
        for row in rows {
            let job = row?;
            if job.ends_at.is_some_and(|end| now >= end) {
                conn.execute("UPDATE cron_jobs SET enabled = 0 WHERE id = ?1", params![job.id])?;
            } else if jobs.len() < limit && job.next_run <= now && job.window_error(now).is_none() {
                jobs.push(job);
            }
        }
        Ok(jobs)
    })
}

#[cfg(target_arch = "wasm32")]
pub fn due_jobs(_config: &Config, _now: DateTime<Utc>) -> Result<Vec<CronJob>> {
    Ok(Vec::new())
}

pub fn update_job(config: &Config, job_id: &str, patch: CronJobPatch) -> Result<CronJob> {
    update_job_with_access_limit(config, job_id, patch, true)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn update_job_with_access_limit(
    config: &Config,
    job_id: &str,
    patch: CronJobPatch,
    full_access_allowed: bool,
) -> Result<CronJob> {
    let job = with_connection(config, |conn| {
        update_job_record(conn, job_id, patch, full_access_allowed)
    })?;
    super::scheduler::notify_schedule_changed();
    Ok(job)
}

#[cfg(not(target_arch = "wasm32"))]
fn update_job_record(
    conn: &Connection,
    job_id: &str,
    patch: CronJobPatch,
    full_access_allowed: bool,
) -> Result<CronJob> {
    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
    let mut job = read_job(&tx, job_id)?;
    if !full_access_allowed && patch.full_access.unwrap_or(job.full_access) {
        anyhow::bail!("A scheduled task cannot exceed the session's access level");
    }
    let mut schedule_changed = false;
    let window_changed = patch.starts_at.is_some() || patch.ends_at.is_some();
    let resuming = patch.enabled == Some(true);
    if let Some(starts_at) = patch.starts_at {
        job.starts_at = starts_at;
    }
    if let Some(ends_at) = patch.ends_at {
        job.ends_at = ends_at;
    }
    validate_window(job.starts_at, job.ends_at)?;

    if let Some(schedule) = patch.schedule {
        validate_schedule(&schedule, Utc::now())?;
        job.schedule = schedule;
        job.expression = schedule_cron_expression(&job.schedule).unwrap_or_default();
        schedule_changed = true;
    }
    if let Some(job_type) = patch.job_type {
        job.job_type = job_type;
    }
    if let Some(command) = patch.command {
        job.command = command;
    }
    if let Some(prompt) = patch.prompt {
        job.prompt = Some(prompt);
    }
    if let Some(name) = patch.name {
        job.name = Some(name);
    }
    if let Some(enabled) = patch.enabled {
        job.enabled = enabled;
    }
    let delivery_patch = patch.delivery.as_ref().map(|delivery| {
        super::delivery::validate_stored_target(delivery)?;
        Ok::<_, anyhow::Error>(serde_json::to_string(delivery)?)
    }).transpose()?;
    if let Some(model) = patch.model {
        job.model = Some(model).filter(|value| !value.trim().is_empty());
    }
    job.reasoning_effort = patch
        .reasoning_effort
        .unwrap_or(job.reasoning_effort)
        .filter(|_| job.job_type == JobType::Agent);
    job.acp_model_source = patch.acp_model_source.unwrap_or(job.acp_model_source)
        .filter(|_| job.job_type == JobType::Agent);
    job.tool_ids = patch.tool_ids.unwrap_or(job.tool_ids)
        .filter(|_| job.job_type == JobType::Agent);
    if let Some(target) = patch.session_target {
        job.session_target = target;
    }
    if let Some(delete_after_run) = patch.delete_after_run {
        job.delete_after_run = delete_after_run;
    }
    let agent_changed = patch.agent.as_deref().is_some_and(|agent| {
        agent.trim() != job.agent.as_deref().unwrap_or_default().trim()
    });
    if let Some(agent) = patch.agent {
        job.agent = Some(agent);
    }
    if let Some(acp_agent) = patch.acp_agent {
        job.acp_agent = Some(acp_agent);
    }
    job.acp_native_selection = match patch.acp_native_selection {
        Some(selection) => selection,
        None => job.acp_native_selection.filter(|selection| {
            !agent_changed
                && job.job_type == JobType::Agent
                && job.acp_model_source == Some(AcpModelSource::CliLocal)
                && job.acp_agent.as_deref().map(str::trim) == Some(selection.backend.as_str())
        }),
    };
    validate_native_selection(
        &job.job_type, job.acp_model_source, job.acp_agent.as_deref(), job.acp_native_selection.as_ref(),
    )?;
    if let Some(project_path) = patch.project_path {
        job.project_path = Some(project_path).filter(|path| !path.trim().is_empty());
    }
    if let Some(wake) = patch.wake {
        job.wake = wake;
    }
    if let Some(fallbacks) = patch.fallbacks {
        job.fallbacks = normalize_fallbacks(fallbacks);
    }
    if let Some(full_access) = patch.full_access {
        job.full_access = full_access;
    }

    if schedule_changed || window_changed || resuming {
        match next_run_in_window(&job.schedule, job.starts_at, job.ends_at, Utc::now())? {
            Some(next) => job.next_run = next,
            None => job.enabled = false,
        }
    }

    tx.execute(
        "UPDATE cron_jobs
         SET expression = ?1, command = ?2, schedule = ?3, job_type = ?4, prompt = ?5, name = ?6,
             session_target = ?7, model = ?8, enabled = ?9, delivery = COALESCE(?10, delivery), delete_after_run = ?11,
             agent = ?12, acp_agent = ?13, project_path = ?14, wake = ?15, fallbacks = ?16,
             full_access = ?17, next_run = ?18, starts_at = ?19, ends_at = ?20,
             reasoning_effort = ?21, acp_model_source = ?22, tool_ids = ?23, acp_native_selection = ?24
         WHERE id = ?25",
        params![
            job.expression,
            job.command,
            serde_json::to_string(&job.schedule)?,
            <JobType as Into<&str>>::into(job.job_type).to_string(),
            job.prompt,
            job.name,
            job.session_target.as_str(),
            job.model,
            if job.enabled { 1 } else { 0 },
            delivery_patch,
            if job.delete_after_run { 1 } else { 0 },
            job.agent,
            job.acp_agent,
            job.project_path,
            if job.wake { 1 } else { 0 },
            serde_json::to_string(&job.fallbacks)?,
            if job.full_access { 1 } else { 0 },
            job.next_run.to_rfc3339(),
            job.starts_at.map(|at| at.to_rfc3339()),
            job.ends_at.map(|at| at.to_rfc3339()),
            job.reasoning_effort.map(|value| serde_json::to_string(&value)).transpose()?,
            job.acp_model_source.map(|value| serde_json::to_string(&value)).transpose()?,
            job.tool_ids.map(|value| serde_json::to_string(&value)).transpose()?,
            job.acp_native_selection.as_ref().map(serde_json::to_string).transpose()?,
            job.id,
        ],
    )
    .context("Failed to update cron job")?;
    let job = read_job(&tx, job_id)?;
    tx.commit().context("Failed to commit cron job update")?;
    Ok(job)
}

#[cfg(target_arch = "wasm32")]
pub fn update_job_with_access_limit(
    _config: &Config,
    _job_id: &str,
    _patch: CronJobPatch,
    _full_access_allowed: bool,
) -> Result<CronJob> {
    anyhow::bail!("Cron jobs are not supported on WASM")
}

#[cfg(not(target_arch = "wasm32"))]
pub fn record_last_run(
    config: &Config,
    job_id: &str,
    finished_at: DateTime<Utc>,
    success: bool,
    output: &str,
) -> Result<()> {
    let status = if success { "ok" } else { "error" };
    let bounded_output = truncate_cron_output(output);
    with_connection(config, |conn| {
        conn.execute(
            "UPDATE cron_jobs
             SET last_run = ?1, last_status = ?2, last_output = ?3
             WHERE id = ?4",
            params![finished_at.to_rfc3339(), status, bounded_output, job_id],
        )
        .context("Failed to update cron last run fields")?;
        Ok(())
    })
}

#[cfg(target_arch = "wasm32")]
pub fn record_last_run(
    _config: &Config,
    _job_id: &str,
    _finished_at: DateTime<Utc>,
    _success: bool,
    _output: &str,
) -> Result<()> {
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn reschedule_after_run(
    config: &Config,
    job: &CronJob,
    success: bool,
    output: &str,
) -> Result<()> {
    let now = Utc::now();
    let current = get_job(config, &job.id)?;
    let next_run = next_run_in_window(&current.schedule, current.starts_at, current.ends_at, now)?;
    let status = if success { "ok" } else { "error" };
    let bounded_output = truncate_cron_output(output);

    with_connection(config, |conn| {
        conn.execute(
            "UPDATE cron_jobs
             SET next_run = ?1, last_run = ?2, last_status = ?3, last_output = ?4,
                 enabled = CASE WHEN ?5 THEN enabled ELSE 0 END
             WHERE id = ?6",
            params![
                next_run.unwrap_or(current.next_run).to_rfc3339(),
                now.to_rfc3339(),
                status,
                bounded_output,
                next_run.is_some(),
                job.id
            ],
        )
        .context("Failed to update cron job run state")?;
        Ok(())
    })
}

#[cfg(target_arch = "wasm32")]
pub fn reschedule_after_run(
    _config: &Config,
    _job: &CronJob,
    _success: bool,
    _output: &str,
) -> Result<()> {
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn record_run(
    config: &Config,
    job_id: &str,
    started_at: DateTime<Utc>,
    finished_at: DateTime<Utc>,
    status: &str,
    output: Option<&str>,
    duration_ms: i64,
) -> Result<()> {
    let bounded_output = output.map(truncate_cron_output);
    with_connection(config, |conn| {
        let tx = conn.unchecked_transaction()?;

        tx.execute(
            "INSERT INTO cron_runs (job_id, started_at, finished_at, status, output, duration_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                job_id,
                started_at.to_rfc3339(),
                finished_at.to_rfc3339(),
                status,
                bounded_output.as_deref(),
                duration_ms,
            ],
        )
        .context("Failed to insert cron run")?;

        let keep = i64::from(config.cron.max_run_history.max(1));
        tx.execute(
            "DELETE FROM cron_runs
             WHERE job_id = ?1
               AND id NOT IN (
                 SELECT id FROM cron_runs
                 WHERE job_id = ?1
                 ORDER BY started_at DESC, id DESC
                 LIMIT ?2
               )",
            params![job_id, keep],
        )
        .context("Failed to prune cron run history")?;

        tx.commit().context("Failed to commit cron run transaction")?;
        Ok(())
    })
}

#[cfg(target_arch = "wasm32")]
pub fn record_run(
    _config: &Config,
    _job_id: &str,
    _started_at: DateTime<Utc>,
    _finished_at: DateTime<Utc>,
    _status: &str,
    _output: Option<&str>,
    _duration_ms: i64,
) -> Result<()> {
    Ok(())
}

fn truncate_cron_output(output: &str) -> String {
    if output.len() <= MAX_CRON_OUTPUT_BYTES {
        return output.to_string();
    }

    if MAX_CRON_OUTPUT_BYTES <= TRUNCATED_OUTPUT_MARKER.len() {
        return TRUNCATED_OUTPUT_MARKER.to_string();
    }

    let mut cutoff = MAX_CRON_OUTPUT_BYTES - TRUNCATED_OUTPUT_MARKER.len();
    while cutoff > 0 && !output.is_char_boundary(cutoff) {
        cutoff -= 1;
    }

    let mut truncated = output[..cutoff].to_string();
    truncated.push_str(TRUNCATED_OUTPUT_MARKER);
    truncated
}

#[derive(Debug)]
pub struct CronHistoryRecord {
    pub run: CronRun,
    pub name: Option<String>,
}

pub const CRON_HISTORY_LIMIT: usize = 200;

#[cfg(not(target_arch = "wasm32"))]
pub fn list_history(config: &Config) -> Result<Vec<CronHistoryRecord>> {
    with_connection(config, |conn| {
        let mut stmt = conn.prepare(
            "SELECT r.id, r.job_id, r.started_at, r.finished_at, r.status, r.output,
                    r.duration_ms, j.name
             FROM cron_runs r JOIN cron_jobs j ON j.id = r.job_id
             ORDER BY r.started_at DESC, r.id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![(CRON_HISTORY_LIMIT + 1) as i64], |row| {
            Ok(CronHistoryRecord {
                run: map_run_row(row)?,
                name: row.get(7)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(Into::into)
    })
}

#[cfg(target_arch = "wasm32")]
pub fn list_history(_config: &Config) -> Result<Vec<CronHistoryRecord>> {
    anyhow::bail!("Cron history is not supported on WASM")
}

#[cfg(not(target_arch = "wasm32"))]
pub fn list_runs(config: &Config, job_id: &str, limit: usize) -> Result<Vec<CronRun>> {
    with_connection(config, |conn| {
        let lim = i64::try_from(limit.max(1)).context("Run history limit overflow")?;
        let mut stmt = conn.prepare(
            "SELECT id, job_id, started_at, finished_at, status, output, duration_ms
             FROM cron_runs
             WHERE job_id = ?1
             ORDER BY started_at DESC, id DESC
             LIMIT ?2",
        )?;

        let rows = stmt.query_map(params![job_id, lim], map_run_row)?;

        let mut runs = Vec::new();
        for row in rows {
            runs.push(row?);
        }
        Ok(runs)
    })
}

#[cfg(target_arch = "wasm32")]
pub fn list_runs(_config: &Config, _job_id: &str, _limit: usize) -> Result<Vec<CronRun>> {
    Ok(Vec::new())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn get_run(config: &Config, run_id: i64, job_id: Option<&str>) -> Result<Option<CronRun>> {
    use rusqlite::OptionalExtension;
    with_connection(config, |conn| {
        conn.query_row(
            "SELECT id, job_id, started_at, finished_at, status, output, duration_ms
             FROM cron_runs WHERE id = ?1 AND (?2 IS NULL OR job_id = ?2)",
            params![run_id, job_id],
            map_run_row,
        ).optional().map_err(Into::into)
    })
}

#[cfg(target_arch = "wasm32")]
pub fn get_run(_config: &Config, _run_id: i64, _job_id: Option<&str>) -> Result<Option<CronRun>> {
    anyhow::bail!("Cron history is not supported on WASM")
}

#[cfg(not(target_arch = "wasm32"))]
fn map_run_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<CronRun> {
    Ok(CronRun {
        id: row.get(0)?,
        job_id: row.get(1)?,
        started_at: parse_rfc3339(&row.get::<_, String>(2)?).map_err(sql_conversion_error)?,
        finished_at: parse_rfc3339(&row.get::<_, String>(3)?).map_err(sql_conversion_error)?,
        status: row.get(4)?,
        output: row.get::<_, Option<String>>(5)?.map(|value| truncate_cron_output(&value)),
        duration_ms: row.get(6)?,
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_rfc3339(raw: &str) -> Result<DateTime<Utc>> {
    let parsed = DateTime::parse_from_rfc3339(raw)
        .with_context(|| format!("Invalid RFC3339 timestamp in cron DB: {raw}"))?;
    Ok(parsed.with_timezone(&Utc))
}

#[cfg(not(target_arch = "wasm32"))]
fn sql_conversion_error(err: anyhow::Error) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(err.into())
}

#[cfg(not(target_arch = "wasm32"))]
fn map_cron_job_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<CronJob> {
    let expression: String = row.get(1)?;
    let schedule_raw: Option<String> = row.get(3)?;
    let schedule =
        decode_schedule(schedule_raw.as_deref(), &expression).map_err(sql_conversion_error)?;

    let delivery_raw: Option<String> = row.get(10)?;
    let delivery = decode_delivery(delivery_raw.as_deref()).map_err(sql_conversion_error)?;
    let fallbacks_raw: Option<String> = row.get(21)?;
    let fallbacks = decode_fallbacks(fallbacks_raw.as_deref()).map_err(sql_conversion_error)?;
    let full_access = row.get::<_, i64>(22)? != 0;

    let next_run_raw: String = row.get(13)?;
    let last_run_raw: Option<String> = row.get(14)?;
    let created_at_raw: String = row.get(12)?;

    let job = CronJob {
        id: row.get(0)?,
        expression,
        schedule,
        command: row.get(2)?,
        job_type: row.get(4)?,
        prompt: row.get(5)?,
        name: row.get(6)?,
        session_target: SessionTarget::parse(&row.get::<_, String>(7)?),
        model: row.get(8)?,
        reasoning_effort: row
            .get::<_, Option<String>>(25)?
            .map(|raw| serde_json::from_str(&raw))
            .transpose()
            .map_err(|err| sql_conversion_error(err.into()))?,
        acp_model_source: row.get::<_, Option<String>>(26)?
            .map(|raw| serde_json::from_str(&raw)).transpose()
            .map_err(|err| sql_conversion_error(err.into()))?,
        tool_ids: row.get::<_, Option<String>>(27)?
            .map(|raw| serde_json::from_str(&raw)).transpose()
            .map_err(|err| sql_conversion_error(err.into()))?,
        acp_native_selection: row.get::<_, Option<String>>(28)?
            .map(|raw| serde_json::from_str(&raw)).transpose()
            .map_err(|err| sql_conversion_error(err.into()))?,
        agent: row.get(17)?,
        acp_agent: row.get(18)?,
        project_path: row.get(19)?,
        wake: row.get::<_, i64>(20)? != 0,
        fallbacks,
        full_access,
        enabled: row.get::<_, i64>(9)? != 0,
        delivery,
        delete_after_run: row.get::<_, i64>(11)? != 0,
        created_at: parse_rfc3339(&created_at_raw).map_err(sql_conversion_error)?,
        next_run: parse_rfc3339(&next_run_raw).map_err(sql_conversion_error)?,
        starts_at: row
            .get::<_, Option<String>>(23)?
            .map(|raw| parse_rfc3339(&raw))
            .transpose()
            .map_err(sql_conversion_error)?,
        ends_at: row
            .get::<_, Option<String>>(24)?
            .map(|raw| parse_rfc3339(&raw))
            .transpose()
            .map_err(sql_conversion_error)?,
        last_run: match last_run_raw {
            Some(raw) => Some(parse_rfc3339(&raw).map_err(sql_conversion_error)?),
            None => None,
        },
        last_status: row.get(15)?,
        last_output: row.get(16)?,
    };
    validate_native_selection(
        &job.job_type, job.acp_model_source, job.acp_agent.as_deref(), job.acp_native_selection.as_ref(),
    ).map_err(sql_conversion_error)?;
    Ok(job)
}

#[cfg(not(target_arch = "wasm32"))]
fn decode_schedule(schedule_raw: Option<&str>, expression: &str) -> Result<Schedule> {
    if let Some(raw) = schedule_raw {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return serde_json::from_str(trimmed)
                .with_context(|| format!("Failed to parse cron schedule JSON: {trimmed}"));
        }
    }

    if expression.trim().is_empty() {
        anyhow::bail!("Missing schedule and legacy expression for cron job")
    }

    Ok(Schedule::Cron { expr: expression.to_string(), tz: None })
}

#[cfg(not(target_arch = "wasm32"))]
fn decode_delivery(delivery_raw: Option<&str>) -> Result<DeliveryConfig> {
    if let Some(raw) = delivery_raw {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return serde_json::from_str(trimmed)
                .with_context(|| format!("Failed to parse cron delivery JSON: {trimmed}"));
        }
    }
    Ok(DeliveryConfig::default())
}

#[cfg(not(target_arch = "wasm32"))]
fn decode_fallbacks(fallbacks_raw: Option<&str>) -> Result<Vec<String>> {
    if let Some(raw) = fallbacks_raw {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            let parsed: Vec<String> = serde_json::from_str(trimmed)
                .with_context(|| format!("Failed to parse cron fallbacks JSON: {trimmed}"))?;
            return Ok(normalize_fallbacks(parsed));
        }
    }
    Ok(Vec::new())
}

#[cfg(not(target_arch = "wasm32"))]
fn add_column_if_missing(conn: &Connection, name: &str, sql_type: &str) -> Result<()> {
    let mut stmt = conn.prepare("PRAGMA table_info(cron_jobs)")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let col_name: String = row.get(1)?;
        if col_name == name {
            return Ok(());
        }
    }
    drop(rows);
    drop(stmt);

    match conn.execute(&format!("ALTER TABLE cron_jobs ADD COLUMN {name} {sql_type}"), []) {
        Ok(_) => Ok(()),
        Err(rusqlite::Error::SqliteFailure(err, Some(ref msg)))
            if msg.contains("duplicate column name") =>
        {
            tracing::debug!("Column cron_jobs.{name} already exists (concurrent migration): {err}");
            Ok(())
        }
        Err(e) => Err(e).with_context(|| format!("Failed to add cron_jobs.{name}")),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn migrate_retired_task_pool(conn: &Connection) -> Result<()> {
    let has_legacy_column: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('cron_jobs') WHERE name = 'task_pool')",
        [],
        |row| row.get(0),
    )?;
    if !has_legacy_column {
        return Ok(());
    }

    let has_legacy_jobs: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM cron_jobs WHERE task_pool <> 0)",
        [],
        |row| row.get(0),
    )?;
    if has_legacy_jobs {
        conn.execute(
            "UPDATE cron_jobs SET task_pool = 0, full_access = 0 WHERE task_pool <> 0",
            [],
        )
        .context("Failed to migrate scheduled jobs formerly submitted to the task pool")?;
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn with_connection<T>(
    config: &Config,
    f: impl FnOnce(&Connection) -> Result<T>,
) -> Result<T> {
    let db_path = config.workspace_dir.join("cron").join("jobs.db");
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create cron directory: {}", parent.display()))?;
    }

    let conn = Connection::open(&db_path)
        .with_context(|| format!("Failed to open cron DB: {}", db_path.display()))?;

    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         CREATE TABLE IF NOT EXISTS cron_jobs (
            id               TEXT PRIMARY KEY,
            expression       TEXT NOT NULL,
            command          TEXT NOT NULL,
            schedule         TEXT,
            job_type         TEXT NOT NULL DEFAULT 'shell',
            prompt           TEXT,
            name             TEXT,
            session_target   TEXT NOT NULL DEFAULT 'isolated',
            model            TEXT,
            enabled          INTEGER NOT NULL DEFAULT 1,
            delivery         TEXT,
            delete_after_run INTEGER NOT NULL DEFAULT 0,
            created_at       TEXT NOT NULL,
            next_run         TEXT NOT NULL,
            last_run         TEXT,
            last_status      TEXT,
            last_output      TEXT,
            agent            TEXT,
            acp_agent        TEXT,
            project_path     TEXT,
            wake             INTEGER NOT NULL DEFAULT 0,
            fallbacks        TEXT,
            full_access      INTEGER NOT NULL DEFAULT 0,
            starts_at        TEXT,
            ends_at          TEXT,
            reasoning_effort TEXT,
            acp_model_source TEXT,
            tool_ids         TEXT,
            acp_native_selection TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_cron_jobs_next_run ON cron_jobs(next_run);

        CREATE TABLE IF NOT EXISTS cron_runs (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            job_id      TEXT NOT NULL,
            started_at  TEXT NOT NULL,
            finished_at TEXT NOT NULL,
            status      TEXT NOT NULL,
            output      TEXT,
            duration_ms INTEGER,
            FOREIGN KEY (job_id) REFERENCES cron_jobs(id) ON DELETE CASCADE
        );
        CREATE INDEX IF NOT EXISTS idx_cron_runs_job_id ON cron_runs(job_id);
        CREATE INDEX IF NOT EXISTS idx_cron_runs_started_at ON cron_runs(started_at);
        CREATE INDEX IF NOT EXISTS idx_cron_runs_job_started ON cron_runs(job_id, started_at);",
    )
    .context("Failed to initialize cron schema")?;

    add_column_if_missing(&conn, "schedule", "TEXT")?;
    add_column_if_missing(&conn, "job_type", "TEXT NOT NULL DEFAULT 'shell'")?;
    add_column_if_missing(&conn, "prompt", "TEXT")?;
    add_column_if_missing(&conn, "name", "TEXT")?;
    add_column_if_missing(&conn, "session_target", "TEXT NOT NULL DEFAULT 'isolated'")?;
    add_column_if_missing(&conn, "model", "TEXT")?;
    add_column_if_missing(&conn, "enabled", "INTEGER NOT NULL DEFAULT 1")?;
    add_column_if_missing(&conn, "delivery", "TEXT")?;
    add_column_if_missing(&conn, "delete_after_run", "INTEGER NOT NULL DEFAULT 0")?;
    add_column_if_missing(&conn, "agent", "TEXT")?;
    add_column_if_missing(&conn, "acp_agent", "TEXT")?;
    add_column_if_missing(&conn, "project_path", "TEXT")?;
    add_column_if_missing(&conn, "wake", "INTEGER NOT NULL DEFAULT 0")?;
    add_column_if_missing(&conn, "fallbacks", "TEXT")?;
    add_column_if_missing(&conn, "full_access", "INTEGER NOT NULL DEFAULT 0")?;
    add_column_if_missing(&conn, "starts_at", "TEXT")?;
    add_column_if_missing(&conn, "ends_at", "TEXT")?;
    add_column_if_missing(&conn, "reasoning_effort", "TEXT")?;
    add_column_if_missing(&conn, "acp_model_source", "TEXT")?;
    add_column_if_missing(&conn, "tool_ids", "TEXT")?;
    add_column_if_missing(&conn, "acp_native_selection", "TEXT")?;
    migrate_retired_task_pool(&conn)?;

    f(&conn)
}

fn validate_window(starts_at: Option<DateTime<Utc>>, ends_at: Option<DateTime<Utc>>) -> Result<()> {
    if starts_at.zip(ends_at).is_some_and(|(start, end)| start >= end) {
        anyhow::bail!("Invalid execution window: starts_at must be before ends_at");
    }
    Ok(())
}

pub fn next_run_in_window(
    schedule: &Schedule,
    starts_at: Option<DateTime<Utc>>,
    ends_at: Option<DateTime<Utc>>,
    from: DateTime<Utc>,
) -> Result<Option<DateTime<Utc>>> {
    validate_window(starts_at, ends_at)?;
    if ends_at.is_some_and(|end| from >= end) {
        return Ok(None);
    }
    let base = match starts_at.filter(|start| *start > from) {
        Some(start) if matches!(schedule, Schedule::Every { .. }) => start,
        Some(start) => start.checked_sub_signed(chrono::Duration::nanoseconds(1)).unwrap_or(start),
        None => from,
    };
    let Some(next) = super::schedule::next_occurrence_for_schedule(schedule, base)? else {
        return Ok(None);
    };
    if starts_at.is_some_and(|start| next < start) || ends_at.is_some_and(|end| next >= end) {
        return Ok(None);
    }
    Ok(Some(next))
}

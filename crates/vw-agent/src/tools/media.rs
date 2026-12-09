//! Native agent tools for authenticated, session-owned gateway media jobs.

use std::time::Duration;

use agent_gateway::api::media::{MediaErrorCode, MediaJob, MediaJobId, MediaOperation};
use anyhow::{Context as _, Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::gateway::api::handlers::media::{self, ToolSubmission};

use super::{
    MEDIA_STATUS_TOOL_ID, MEDIA_SUBMIT_TOOL_ID, Tool, ToolCallResult, ToolResult, ToolSpec,
    ToolUseContext, current_tool_use_context,
};

pub(super) enum MediaTool {
    Submit,
    Status,
}

const MAX_BATCH: usize = 4;
const MAX_STATUS_JOBS: usize = 8;
const MAX_WAIT_SECONDS: u64 = 30;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct SubmitArgs {
    operation: MediaOperation,
    #[serde(default)]
    asset_ids: Vec<String>,
    deployment_id: Option<String>,
    model_id: Option<String>,
    text: Option<String>,
    attachment_index: Option<usize>,
    count: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StatusArgs {
    job_id: Option<MediaJobId>,
    job_ids: Option<Vec<MediaJobId>>,
    #[serde(default)]
    wait_seconds: u64,
}

struct Outcome {
    single: bool,
    jobs: Vec<MediaJob>,
    errors: Vec<Value>,
}

impl Outcome {
    fn from_results(
        single: bool,
        results: impl IntoIterator<Item = (MediaJobId, Result<MediaJob, MediaErrorCode>)>,
    ) -> Result<Self> {
        let mut outcome = Self { single, jobs: Vec::new(), errors: Vec::new() };
        for (job_id, result) in results {
            match result {
                Ok(job) => outcome.jobs.push(job),
                Err(code) if single => anyhow::bail!(code.message()),
                Err(code) => outcome.errors.push(json!({ "job_id": job_id, "code": code })),
            }
        }
        Ok(outcome)
    }

    fn output(&self) -> Value {
        if self.single {
            json!(self.jobs[0])
        } else {
            json!({ "jobs": self.jobs, "errors": self.errors })
        }
    }
}

fn active_context() -> Result<std::sync::Arc<ToolUseContext>> {
    current_tool_use_context()
        .filter(|context| context.media_authority().is_some())
        .context("Media tool denied: an authenticated gateway session is required")
}

fn submission_id(context: &ToolUseContext) -> Result<MediaJobId> {
    let turn = context
        .message_id()
        .or_else(|| context.turn_id())
        .context("Media submission requires a tool turn ID")?;
    let call = context.tool_call_id().context("Media submission requires a tool call ID")?;
    let mut hash = Sha256::new();
    hash.update(b"shiju:media-tool:submit:v1");
    for value in [context.session(), turn, call] {
        hash.update((value.len() as u64).to_le_bytes());
        hash.update(value.as_bytes());
    }
    let digest = hash.finalize();
    let bytes = digest[..16].try_into().expect("hash prefix is 16 bytes");
    Ok(uuid::Builder::from_random_bytes(bytes).into_uuid())
}

impl MediaTool {
    async fn run(&self, input: Value) -> Result<Outcome> {
        let context = active_context()?;
        match self {
            Self::Submit => {
                let args: SubmitArgs = serde_json::from_value(input)
                    .map_err(|_| anyhow::anyhow!("Invalid media submission arguments"))?;
                submit(&context, args).await
            }
            Self::Status => {
                let args: StatusArgs = serde_json::from_value(input)
                    .map_err(|_| anyhow::anyhow!("Invalid media status arguments"))?;
                status(&context, args).await
            }
        }
    }
}

async fn submit(context: &ToolUseContext, args: SubmitArgs) -> Result<Outcome> {
    let count = args.count.unwrap_or(1);
    ensure!((1..=MAX_BATCH).contains(&count), "Invalid media batch size");
    ensure!(
        count == 1
            || matches!(
                args.operation,
                MediaOperation::ImageGenerate
                    | MediaOperation::ImageEdit
                    | MediaOperation::VideoGenerate
                    | MediaOperation::SpeechSynthesize
            ),
        "Media batches require an image, video or speech output operation"
    );
    let base_id = submission_id(context)?;
    let results = futures_util::future::join_all((0..count).map(|index| {
        let args = args.clone();
        async move {
            let id = if index == 0 {
                base_id
            } else {
                let mut hash = Sha256::new();
                hash.update(b"shiju:media-tool:batch:v1");
                hash.update(base_id.as_bytes());
                hash.update((index as u64).to_le_bytes());
                let bytes = hash.finalize()[..16].try_into().expect("hash prefix is 16 bytes");
                uuid::Builder::from_random_bytes(bytes).into_uuid()
            };
            let job = media::submit_for_tool(
                context,
                ToolSubmission {
                    request_id: id,
                    operation: args.operation,
                    deployment_id: args.deployment_id,
                    model_id: args.model_id,
                    text: args.text,
                    asset_ids: args.asset_ids,
                    attachment_index: args.attachment_index,
                },
            )
            .await;
            (id, job)
        }
    }))
    .await;
    let mut outcome = Outcome::from_results(count == 1, results)?;
    outcome.jobs.sort_by_key(|job| (job.created_at_ms, job.id));
    Ok(outcome)
}

async fn status(context: &ToolUseContext, args: StatusArgs) -> Result<Outcome> {
    let single = args.job_id.is_some();
    let ids = match (args.job_id, args.job_ids) {
        (Some(id), None) => vec![id],
        (None, Some(ids)) if (1..=MAX_STATUS_JOBS).contains(&ids.len()) => ids,
        _ => anyhow::bail!("Provide job_id or a list of up to {MAX_STATUS_JOBS} job_ids"),
    };
    ensure!(args.wait_seconds <= MAX_WAIT_SECONDS, "Invalid media wait duration");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(args.wait_seconds);
    let abort = context.abort_token().cloned().unwrap_or_default();
    let mut jobs = media::jobs_for_tool(context, ids.clone())
        .await
        .map_err(|code| anyhow::anyhow!(code.message()))?;
    loop {
        let pending: Vec<_> = jobs
            .iter()
            .enumerate()
            .filter_map(|(index, job)| {
                job.as_ref().ok().filter(|job| job.state.is_pending()).map(|_| index)
            })
            .collect();
        if pending.is_empty() || tokio::time::Instant::now() >= deadline {
            break;
        }
        tokio::select! {
            () = abort.cancelled() => anyhow::bail!("Media wait canceled"),
            () = tokio::time::sleep_until(deadline) => break,
            () = tokio::time::sleep(Duration::from_secs(2)) => {}
        }
        let next =
            media::jobs_for_tool(context, pending.iter().map(|index| ids[*index]).collect()).await;
        match next {
            Ok(next) => {
                for (index, job) in pending.into_iter().zip(next) {
                    jobs[index] = job;
                }
            }
            Err(MediaErrorCode::Backpressure) => {}
            Err(code) => anyhow::bail!(code.message()),
        }
    }
    Outcome::from_results(single, ids.into_iter().zip(jobs))
}

#[async_trait::async_trait]
impl Tool for MediaTool {
    fn name(&self) -> &str {
        match self {
            Self::Submit => MEDIA_SUBMIT_TOOL_ID,
            Self::Status => MEDIA_STATUS_TOOL_ID,
        }
    }

    fn description(&self) -> &str {
        match self {
            Self::Submit => {
                concat!(
                    "Generate or edit images, generate videos or speech, transcribe audio, or analyze images and videos. ",
                    "Pass the media model requested by the user as model_id (model ID or provider/model ID). ",
                    "The picker selection applies to its matching operation. Otherwise the gateway uses the configured default or a compatible model. ",
                    "For a user-attached image use its 1-based attachment_index. For a previously generated image pass its session asset ID in asset_ids. ",
                    "Use count for up to four outputs with the same prompt, or separate calls for distinct prompts, models, or operations. For larger requests, wait for earlier jobs before starting the next group. ",
                    "Submission only starts jobs. Follow with media_status using wait_seconds and the returned IDs, ",
                    "then summarize the completed results, failures and any still running. Only stop at submission if the user asks to run in the background."
                )
            }
            Self::Status => {
                concat!(
                    "Check one or more media jobs owned by this session. Set wait_seconds to 30 to wait for results, ",
                    "or omit it for an immediate status check. If jobs are still running and the user expects results, ",
                    "wait again on their existing IDs. Use successful output asset IDs for follow-up edits. ",
                    "Treat canceled, failed, and submission_unknown as terminal. Never submit a duplicate of a job with unknown submission status."
                )
            }
        }
    }

    fn parameters_schema(&self) -> Value {
        match self {
            Self::Submit => json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["operation"],
                "properties": {
                    "operation": {
                        "type": "string",
                        "enum": [
                            MediaOperation::ImageGenerate, MediaOperation::ImageEdit,
                            MediaOperation::VideoGenerate, MediaOperation::SpeechSynthesize,
                            MediaOperation::AudioTranscribe, MediaOperation::ImageUnderstand,
                            MediaOperation::VideoUnderstand
                        ]
                    },
                    "text": { "type": "string", "description": "Prompt or speech text." },
                    "asset_ids": {
                        "type": "array", "maxItems": 8, "items": { "type": "string" },
                        "description": "Current session media asset IDs."
                    },
                    "attachment_index": {
                        "type": "integer", "minimum": 1,
                        "description": "1-based image attachment from the current user message. Do not provide file paths."
                    },
                    "count": {
                        "type": "integer", "minimum": 1, "maximum": MAX_BATCH,
                        "description": "Number of separate image, video or speech jobs with the same prompt. Defaults to 1."
                    },
                    "deployment_id": { "type": "string", "description": "Optional authorized media deployment ID." },
                    "model_id": { "type": "string", "description": "Optional compatible media model ID or provider/model ID." }
                }
            }),
            Self::Status => json!({
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "job_id": { "type": "string", "description": "Use this or job_ids." },
                    "job_ids": {
                        "type": "array", "minItems": 1, "maxItems": MAX_STATUS_JOBS,
                        "items": { "type": "string" },
                        "description": "Use this to wait for multiple jobs together."
                    },
                    "wait_seconds": { "type": "integer", "minimum": 0, "maximum": MAX_WAIT_SECONDS }
                }
            }),
        }
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec::new(self.name(), self.description(), self.parameters_schema())
            .with_read_only(self.is_read_only())
            .with_strict(false)
    }

    fn is_read_only(&self) -> bool {
        matches!(self, Self::Status)
    }

    fn to_audit_input(&self, input: &Value) -> Value {
        match self {
            Self::Submit => json!({"operation": input.get("operation").and_then(|operation| {
                serde_json::from_value::<MediaOperation>(operation.clone()).ok()
            })}),
            Self::Status => json!({"job_id": input.get("job_id").and_then(|id| {
                serde_json::from_value::<MediaJobId>(id.clone()).ok()
            })}),
        }
    }

    async fn check_permissions(&self, _input: &Value) -> Result<()> {
        active_context().map(|_| ())
    }

    async fn execute(&self, input: Value) -> Result<ToolResult> {
        let outcome = self.run(input).await?;
        Ok(ToolResult { success: true, output: outcome.output().to_string(), error: None })
    }

    async fn call(&self, input: Value) -> Result<ToolCallResult> {
        let outcome = self.run(input).await?;
        let reference = |job: &MediaJob| json!({ "id": job.id, "operation": job.operation, "session_id": job.session_id });
        let metadata = if outcome.single {
            json!({ "media_job": reference(&outcome.jobs[0]) })
        } else {
            json!({ "media_jobs": outcome.jobs.iter().map(reference).collect::<Vec<_>>() })
        };
        let output = outcome.output();
        Ok(ToolCallResult {
            data: output.clone(),
            model_result: output,
            render_hint: Some(tool_types::ToolRenderHint { metadata, ..Default::default() }),
            ..Default::default()
        })
    }
}

#[cfg(test)]
#[path = "media_tests.rs"]
mod tests;

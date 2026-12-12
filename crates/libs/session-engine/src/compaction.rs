use agent_bus as bus;
use agent_config::runtime as config;
use ordered_id as id;
use agent_project::instance;
use model_types as provider;
use crate::message;
use agent_skills::session_state::SkillListingSessionState;
use agent_text::token;
use crate::invoked_skill_context as context_governance;
use serde_json::json;

pub mod event {
    use agent_bus as bus;

    pub const COMPACTED: bus::Definition = bus::Definition { r#type: "session.compacted" };
}

pub async fn is_overflow(tokens: &message::TokenInfo, model: &provider::Model) -> bool {
    let _cfg = config::get().await;
    let count = tokens.total.unwrap_or_else(|| {
        tokens
            .input
            .saturating_add(tokens.output)
            .saturating_add(tokens.cache.read)
            .saturating_add(tokens.cache.write)
    });
    crate::compaction_budget::should_compact(count.max(0) as u64, &model.limit)
}

pub const PRUNE_MINIMUM: u64 = 20_000;

pub const PRUNE_PROTECT: u64 = 40_000;

pub fn restore_invoked_skills_after_compaction(
    llm_messages: &mut Vec<serde_json::Value>,
    skills: &SkillListingSessionState,
    agent_id: &str,
    reload_agents: impl FnOnce(),
) -> Result<Vec<context_governance::InvokedSkillContextUpdate>, String> {
    reload_agents();
    let replays = skills.restore_invoked(agent_id)?;
    Ok(context_governance::restore_invoked_skill_context(llm_messages, &replays))
}

const PRUNE_PROTECTED_TOOLS: [&str; 1] = ["skill"];

pub fn now_ms() -> u64 {
    web_time::SystemTime::now()
        .duration_since(web_time::SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn instance_directory_opt() -> Option<String> {
    let d = instance::directory();
    if d.is_empty() { None } else { Some(d) }
}

pub async fn prune(session_id: &str) -> Result<(), session_info::Error> {
    let _history = message::lock_history(session_id).await;
    let _cfg = config::get().await;

    let mut msgs = message::messages(session_id, None).await?;
    msgs.sort_by(|a, b| a.info.id().cmp(b.info.id()));

    let mut total: u64 = 0;
    let mut pruned: u64 = 0;
    let mut to_prune: Vec<message::Part> = Vec::new();
    let mut turns: u64 = 0;

    'outer: for msg in msgs.iter().rev() {
        if matches!(msg.info, message::Info::User(_)) {
            turns += 1;
        }

        if turns < 2 {
            continue;
        }

        if let message::Info::Assistant(a) = &msg.info
            && a.summary == Some(true) {
                break 'outer;
            }

        for part in msg.parts.iter().rev() {
            let message::Part::Tool(tp) = part else { continue };

            let message::ToolState::Completed(st) = &tp.state else { continue };

            if PRUNE_PROTECTED_TOOLS.contains(&tp.tool.as_str()) {
                continue;
            }

            if st.time.compacted.is_some() {
                break 'outer;
            }

            let estimate = token::estimate(&st.output);
            total = total.saturating_add(estimate);

            if total > PRUNE_PROTECT {
                pruned = pruned.saturating_add(estimate);
                to_prune.push(part.clone());
            }
        }
    }

    if pruned > PRUNE_MINIMUM {
        let ts = now_ms();
        for mut part in to_prune {
            let message::Part::Tool(tp) = &mut part else { continue };
            let message::ToolState::Completed(st) = &mut tp.state else { continue };
            st.time.compacted = Some(ts);
            message::update_part(&part).await?;
        }
    }

    Ok(())
}

#[derive(Debug, Clone)]
pub struct ProcessInput {
    pub parent_id: String,
    pub messages: Vec<message::WithParts>,
    pub session_id: String,
    pub auto: bool,
}

pub fn extract_compaction_text(messages: &[message::WithParts]) -> String {
    let mut out = String::new();
    for message in messages {
        let role = match &message.info {
            message::Info::User(_) => "user",
            message::Info::Assistant(_) => "assistant",
        };
        for part in &message.parts {
            let text = match part {
                message::Part::Text(part) => part.text.trim().to_string(),
                message::Part::Tool(_)
                | message::Part::File(_)
                | message::Part::Subtask(_)
                | message::Part::Patch(_) => serde_json::to_string(part)
                    .expect("message parts contain serializable JSON values"),
                _ => continue,
            };
            if text.is_empty() {
                continue;
            }
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(role);
            out.push_str(": ");
            out.push_str(&text);
        }
    }
    out
}

#[derive(Debug, Clone)]
pub struct InternalCompactionRequest {
    pub prompt: String,
    pub tools: Vec<String>,
}

pub use session_port::{CompactionStats, CompactionOutcome};

fn compaction_boundary(input: &ProcessInput) -> Option<usize> {
    let boundary =
        input.messages.iter().position(|message| message.info.id() == input.parent_id)?;
    if !matches!(input.messages[boundary].info, message::Info::User(_)) || boundary == 0 {
        return None;
    }
    let has_content = input.messages[..boundary].iter().flat_map(|message| &message.parts).any(
        |part| match part {
            message::Part::Text(text) => text.ignored != Some(true) && !text.text.trim().is_empty(),
            message::Part::Tool(_)
            | message::Part::File(_)
            | message::Part::Subtask(_)
            | message::Part::Patch(_) => true,
            _ => false,
        },
    );
    has_content.then_some(boundary)
}

pub fn internal_summary_prompt(context: &str) -> String {
    format!(
        "Summarize the conversation below for a future continuation. Preserve decisions,\nopen work, constraints, and important technical details. Return only the summary.\n\n---\n{context}\n---"
    )
}

fn valid_summary(summary: String) -> Result<String, String> {
    let summary = summary.trim().to_string();
    if summary.is_empty() {
        return Err("internal compaction generated an empty summary".to_string());
    }
    Ok(summary)
}

pub fn model_history(messages: &[message::WithParts]) -> Vec<serde_json::Value> {
    messages
        .iter()
        .map(|message| {
            let role = match message.info {
                message::Info::User(_) => "user",
                message::Info::Assistant(_) => "assistant",
            };
            let content = message
                .parts
                .iter()
                .filter_map(|part| match part {
                    message::Part::Text(text) if text.ignored != Some(true) => {
                        Some(text.text.clone())
                    }
                    message::Part::Tool(_)
                    | message::Part::File(_)
                    | message::Part::Subtask(_)
                    | message::Part::Patch(_) => serde_json::to_string(part).ok(),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n");
            json!({"role": role, "content": content})
        })
        .collect()
}

fn checkpoint_source<H: CompactionHost>(input: &ProcessInput, boundary: usize) -> Result<Vec<serde_json::Value>, session_info::Error> {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(snapshot) = H::snapshot(&input.session_id).map_err(session_info::Error::Runtime)?
        && let Some(source) = snapshot_checkpoint_source(&snapshot, &input.parent_id, H::project_message) { return Ok(source); }
    Ok(model_history(&input.messages[..boundary]))
}

pub fn snapshot_checkpoint_source(
    snapshot: &session_port::ui_types::ChatSession,
    boundary_id: &str,
    project_message: impl Fn(&session_port::ui_types::ChatMessage) -> Vec<serde_json::Value>,
) -> Option<Vec<serde_json::Value>> {
    let boundary = snapshot.message_ids.iter().position(|id| id.as_deref() == Some(boundary_id))?;
    if boundary == 0 || snapshot.messages.get(boundary)?.role != session_port::ui_types::ChatRole::User {
        return None;
    }
    Some(
        snapshot.messages[..boundary]
            .iter()
            .flat_map(|message| {
                project_message(message)
            })
            .collect(),
    )
}

async fn compact_with_summary<H: CheckpointHost>(
    input: ProcessInput,
    model_result: Result<String, String>,
    source: &[serde_json::Value],
    model: &provider::Model,
) -> Result<CompactionOutcome, session_info::Error> {
    let Some(boundary) = compaction_boundary(&input) else {
        return Ok(CompactionOutcome::NotNeeded { history: input.messages });
    };
    let summary = match model_result.and_then(valid_summary) {
        Ok(summary) => summary,
        Err(error) => return Ok(CompactionOutcome::Failed { history: input.messages, error }),
    };
    super::compaction_checkpoint::save(&checkpoint_scope::<H>(), &input.session_id, source, &summary, None)
        .await
        .map_err(|error| session_info::Error::Runtime(anyhow::anyhow!(error)))?;
    H::emit_compaction(
        &input.session_id,
        &input.parent_id,
        &format!("{}/{}", model.provider_id, model.id),
        input.auto,
        true,
    )
    .await
    .map_err(session_info::Error::Runtime)?;
    let history = input.messages.clone();
    Ok(CompactionOutcome::Compacted {
        history,
        stats: CompactionStats {
            covered_messages: boundary,
            covered_parts: input.messages[..boundary]
                .iter()
                .map(|message| message.parts.len())
                .sum(),
            summary_chars: summary.chars().count(),
        },
    })
}

pub async fn process<H: CompactionHost>(
    input: ProcessInput,
    model: &provider::Model,
) -> Result<CompactionOutcome, session_info::Error> {
    if compaction_boundary(&input).is_none() {
        return Ok(CompactionOutcome::NotNeeded { history: input.messages });
    }
    let context = plugin_hooks::hook_compact::context::<H>(
        &input.session_id,
        &input.parent_id,
        &format!("{}/{}", model.provider_id, model.id),
    )
    .await
    .map_err(session_info::Error::Runtime)?;
    tool_context::context::scope_tool_use_context(context, process_inner::<H>(input, model)).await
}

async fn process_inner<H: CompactionHost>(
    input: ProcessInput,
    model: &provider::Model,
) -> Result<CompactionOutcome, session_info::Error> {
    let Some(boundary) = compaction_boundary(&input) else {
        return Ok(CompactionOutcome::NotNeeded { history: input.messages });
    };
    plugin_hooks::hook_compact::emit::<H>(
        &input.session_id,
        &input.parent_id,
        &format!("{}/{}", model.provider_id, model.id),
        input.auto,
        false,
    )
    .await
    .map_err(session_info::Error::Runtime)?;
    let source = checkpoint_source::<H>(&input, boundary)?;
    let context = super::compaction_checkpoint::restore(&checkpoint_scope::<H>(), &input.session_id, &source)
        .await
        .map_err(|error| session_info::Error::Runtime(anyhow::anyhow!(error)))?;
    let cfg = config::get_project_for_tenant(
        &H::current_tenant_scope(),
        std::path::Path::new(&agent_project::instance::directory()),
    )
    .await
    .map_err(|error| session_info::Error::Runtime(anyhow::anyhow!(error)))?;
    let model_result = H::summarize_async(
        input.session_id.clone(),
        context,
        format!("{}/{}", model.provider_id, model.id),
        cfg.reliability,
        model.limit.clone(),
    )
    .await;
    let outcome = compact_with_summary::<H>(input, model_result, &source, model).await?;
    if matches!(outcome, CompactionOutcome::Compacted { .. }) {
        let session_id = match &outcome {
            CompactionOutcome::Compacted { history, .. } => history
                .first()
                .map(|message| match &message.info {
                    message::Info::User(user) => user.session_id.clone(),
                    message::Info::Assistant(assistant) => assistant.session_id.clone(),
                })
                .unwrap_or_default(),
            _ => String::new(),
        };
        let _ = bus::publish(
            event::COMPACTED,
            json!({ "sessionID": session_id }),
            instance_directory_opt(),
        );
    }
    Ok(outcome)
}

pub async fn process_session<H: CompactionHost>(
    session_id: &str,
    parent_id: &str,
    auto: bool,
) -> Result<CompactionOutcome, session_info::Error> {
    let mut messages = message::messages(session_id, None).await?;
    messages.sort_by(|left, right| left.info.id().cmp(right.info.id()));

    let model_ref = messages
        .iter()
        .find_map(|message| {
            (message.info.id() == parent_id).then(|| match &message.info {
                message::Info::User(user) => Some(user.model.clone()),
                message::Info::Assistant(_) => None,
            })
        })
        .flatten()
        .ok_or_else(|| {
            session_info::Error::Runtime(anyhow::anyhow!(
                "compaction boundary must be an existing user message"
            ))
        })?;
    if model_ref.provider_id.trim().is_empty() || model_ref.model_id.trim().is_empty() {
        return Err(session_info::Error::Runtime(anyhow::anyhow!(
            "compaction boundary has no model reference"
        )));
    }
    let model = H::get_model(&model_ref.provider_id, &model_ref.model_id).await.map_err(
        |error| {
            session_info::Error::Runtime(anyhow::anyhow!(error.to_string()))
        },
    )?;
    process::<H>(
        ProcessInput {
            parent_id: parent_id.to_string(),
            messages,
            session_id: session_id.to_string(),
            auto,
        },
        &model,
    )
    .await
}

pub async fn process_with_summarizer<H: CheckpointHost>(
    input: ProcessInput,
    model: &provider::Model,
    mut summarize: impl FnMut(&InternalCompactionRequest) -> Result<String, String>,
) -> Result<CompactionOutcome, session_info::Error> {
    let Some(boundary) = compaction_boundary(&input) else {
        return Ok(CompactionOutcome::NotNeeded { history: input.messages });
    };
    H::emit_compaction(
        &input.session_id,
        &input.parent_id,
        &format!("{}/{}", model.provider_id, model.id),
        input.auto,
        false,
    )
    .await
    .map_err(session_info::Error::Runtime)?;
    let context = extract_compaction_text(&input.messages[..boundary]);
    let result = summarize(&InternalCompactionRequest {
        prompt: internal_summary_prompt(&context),
        tools: Vec::new(),
    });
    let source = model_history(&input.messages[..boundary]);
    compact_with_summary::<H>(input, result, &source, model).await
}

#[derive(Debug, Clone)]
pub struct CreateInput {
    pub session_id: String,
    pub agent: String,
    pub model: message::ModelRef,
    pub auto: bool,
}

pub async fn create(input: CreateInput) -> Result<(), session_info::Error> {
    let _history = message::lock_history(&input.session_id).await;
    let msg_id = id::ascending(id::Prefix::Message, None)?;

    let info = message::Info::User(Box::new(message::UserInfo {
        id: msg_id.clone(),
        session_id: input.session_id.clone(),
        time: message::UserTime { created: now_ms() },
        summary: None,
        agent: input.agent,
        model: input.model,
        system: None,
        tools: None,
        variant: None,
    }));
    message::update_message(&info).await?;

    let part_id = id::ascending(id::Prefix::Part, None)?;
    let part = message::Part::Compaction(message::CompactionPart {
        base: message::PartBase { id: part_id, session_id: input.session_id, message_id: msg_id },
        auto: input.auto,
    });
    message::update_part(&part).await?;

    Ok(())
}

pub fn normalize_native_history(
    history: &[serde_json::Value],
) -> Result<Vec<serde_json::Value>, String> {
    #[cfg(not(target_arch = "wasm32"))]
    return crate::native_history::normalize_history(history).map_err(|error| error.to_string());
    #[cfg(target_arch = "wasm32")]
    Ok(history.to_vec())
}



pub trait CompactionHost: plugin_hooks::host::HookHost {
    fn snapshot(session: &str) -> anyhow::Result<Option<session_port::ui_types::ChatSession>>;
    fn project_message(message: &session_port::ui_types::ChatMessage) -> Vec<serde_json::Value>;
    fn get_model(provider: &str, model: &str) -> impl Future<Output = Result<provider::Model, String>> + Send;
    fn summarize_async(session: String, history: Vec<serde_json::Value>, model: String,
        reliability: config::ReliabilityConfig, limit: provider::ModelLimit) -> impl Future<Output = Result<String, String>> + Send;
}
fn checkpoint_scope<H: CheckpointHost>() -> String {
    crate::compaction_checkpoint::scope_for_directory(&H::checkpoint_tenant(), &instance::directory())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "host_migration_23_tests/compaction.rs"]
mod host_migration_23_tests;

pub trait CheckpointHost {
    fn checkpoint_tenant() -> vw_api_transport::TenantScope;
    fn emit_compaction(session: &str, parent: &str, model: &str, auto: bool, completed: bool) -> impl Future<Output=anyhow::Result<()>> + Send;
}
impl<H: plugin_hooks::host::HookHost> CheckpointHost for H {
    fn checkpoint_tenant() -> vw_api_transport::TenantScope { H::current_tenant_scope() }
    async fn emit_compaction(session: &str,parent: &str,model: &str,auto: bool,completed: bool)->anyhow::Result<()> {
        plugin_hooks::hook_compact::emit::<H>(session,parent,model,auto,completed).await
    }
}

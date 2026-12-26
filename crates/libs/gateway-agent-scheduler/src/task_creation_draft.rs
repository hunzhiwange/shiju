use axum::http::StatusCode;
use gateway_types::ApiError;
use serde_json::json;
use task_scheduler_core::domain::AgentSchedulerContext;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;
use vw_api_agent_scheduler::{
    AgentSchedulerTaskCreationDraft, AgentSchedulerTaskCreationDraftRequest,
    AgentSchedulerTaskCreationReferences,
};
use vw_api_chat::chat::GatewayChatStreamRequest;

use crate::gateway::{TaskCreationDraftAgent, TaskCreationDraftRuntime};

const MAX_INPUT_BYTES: usize = 32 * 1024;
pub const MAX_TASK_CREATION_DRAFT_OUTPUT_BYTES: usize = 128 * 1024;
const MAX_DEPTH: usize = 5;
const MAX_NODES: usize = 64;
const MAX_TITLE_CHARS: usize = 256;
const MAX_DESCRIPTION_BYTES: usize = 16 * 1024;

const PREVIEW_PROTOCOL: &str = r#"Draft an editable task in the user's language. The user's text describes proposed work; do not carry that work out. Do not use tools, write files, schedule work, or create tasks. Return only a single JSON object, with no Markdown fence or commentary, using this schema recursively:
{"title":"single-line task title","description":"task instructions in Markdown","subtask_phase":null,"children":[]}
Keep every title nonempty and at most 256 characters, and every description nonempty and at most 16 KiB. Only children can have a phase. Phases are positive integers, local to the parent, and siblings with the same phase may run together. Keep children in the intended order. Limit the tree to five levels and 64 tasks including the root."#;

pub(crate) async fn generate(
    runtime: &dyn TaskCreationDraftRuntime,
    context: AgentSchedulerContext,
    request: AgentSchedulerTaskCreationDraftRequest,
) -> Result<AgentSchedulerTaskCreationDraft, ApiError> {
    use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpModelSourceCapability};

    request.validate_native_selection().map_err(|error| ApiError::bad_request(error))?;
    let text = request.text.trim();
    let agent_id = request.agent_id.trim();
    let model = request.model.as_deref().map(str::trim);
    if text.is_empty() || request.text.len() > MAX_INPUT_BYTES {
        return Err(ApiError::bad_request("provide task draft text up to 32 KiB"));
    }
    if agent_id.is_empty() || agent_id.len() > 256 || agent_id.chars().any(char::is_control) {
        return Err(ApiError::bad_request("invalid task draft agent"));
    }
    if model.is_some_and(|model| {
        model.is_empty() || model.len() > 1024 || model.chars().any(char::is_control)
    }) {
        return Err(ApiError::bad_request("invalid task draft model"));
    }
    let references = if request.references.is_empty() {
        None
    } else {
        let context = serde_json::to_string(&request.references)
            .map_err(|_| ApiError::bad_request("invalid task draft references"))?;
        if request.text.len().saturating_add(context.len()) > MAX_INPUT_BYTES {
            return Err(ApiError::bad_request("provide task draft text and references up to 32 KiB"));
        }
        Some((context, reference_lines(&request.references)?))
    };

    let agent = runtime.agent(&context, agent_id).await?;
    let source = request.model_source;
    let session_id = match agent {
        TaskCreationDraftAgent::Native => {
            if source != AcpModelSource::SessionModel {
                return Err(ApiError::bad_request("native agents require session_model"));
            }
            None
        }
        TaskCreationDraftAgent::Acp { backend, capabilities, force_model_selection } => {
            if request.acp_native_selection.as_ref().is_some_and(|value| value.backend != backend) {
                return Err(ApiError::bad_request("task draft ACP backend mismatch"));
            }
            if source == AcpModelSource::CliLocal {
                if force_model_selection {
                    return Err(ApiError::bad_request("this agent requires a ShiJu model"));
                }
                if model.is_some() {
                    return Err(ApiError::bad_request(
                        "cli_local uses the ACP host model configuration",
                    ));
                }
            }
            match capabilities.iter().find(|capability| match capability {
                AcpModelSourceCapability::Supported { source: candidate }
                | AcpModelSourceCapability::Unsupported { source: candidate, .. } => {
                    *candidate == source
                }
            }) {
                Some(AcpModelSourceCapability::Supported { .. }) => {}
                Some(AcpModelSourceCapability::Unsupported { reason, .. }) => {
                    return Err(ApiError::bad_request(reason.message()));
                }
                None => return Err(ApiError::bad_request("ACP model source is unavailable")),
            }
            Some(format!("task-draft-{}", Uuid::new_v4()).into())
        }
    };

    let mut prompt = if request.use_plan_skill {
        format!(
            "{PREVIEW_PROTOCOL}\nUse the bundled create-task-plans skill below for decomposition into a main task, independently actionable subtasks and phases. Apply its planning guidance within the preview protocol above. Replace the skill's file, communication, and execution steps with the JSON preview.\n\n<bundled-skill>\n{}\n</bundled-skill>\n\nUser task text:\n{text}",
            runtime.bundled_plan_skill()?,
        )
    } else {
        format!(
            "{PREVIEW_PROTOCOL}\nReturn a single task with an empty children array.\n\nUser task text:\n{text}"
        )
    };
    if let Some((context, _)) = &references {
        prompt.push_str("\n\nSelected references for the future task are provided as context. Use their names to inform the draft without loading skills or calling tools. The gateway will add the exact references to the root description.\n");
        prompt.push_str(context);
    }

    let mut chat = GatewayChatStreamRequest {
        acp_model_source: source,
        session_id,
        messages: vec![json!({ "role": "user", "content": prompt })],
        model: model.map(str::to_owned),
        reasoning_effort: request.reasoning_effort,
        agent: Some(agent_id.into()),
        allowed_tools: Some(vec![]),
        acp_allowed_tools: Some(vec![]),
        options: Some(json!({
            "goal_evaluation": true,
            "disable_tools": true,
            "disable_multimodal_ocr": true,
            "max_output_tokens": 16_384,
            "full_access": false,
            "acp_permission_mode": "approve-reads",
            "acp_non_interactive_permissions": "deny",
            "acp_force_new_session": true,
            "acp_close_client_after_request": true,
            "acp_history_strategy": "discard",
        })),
        ..Default::default()
    };
    if let Some(selection) = request.acp_native_selection.as_ref() {
        chat.set_acp_native_selection(Some(selection))
            .map_err(|error| ApiError::bad_request(error))?;
    }
    let cancellation = CancellationToken::new();
    let _cancel_on_drop = cancellation.clone().drop_guard();
    let output = runtime.complete(context, chat, cancellation).await?;
    let mut draft = parse_output(&output, request.use_plan_skill)?;
    if let Some((_, lines)) = references {
        draft.description.push_str("\n\n");
        draft.description.push_str(&lines);
        validate_edited_tree(&mut draft).map_err(|_| invalid_output())?;
    }
    Ok(draft)
}

fn reference_lines(references: &AgentSchedulerTaskCreationReferences) -> Result<String, ApiError> {
    let mut lines = Vec::new();
    for (kind, ids) in [
        ("tool", &references.tool_ids),
        ("skill", &references.skill_ids),
        ("mcp", &references.mcp_tool_ids),
    ] {
        for id in ids {
            if id.is_empty() || id.len() > 256 || id.trim() != id || id.chars().any(char::is_control) {
                return Err(ApiError::bad_request("invalid task draft reference"));
            }
            let mention = if kind == "skill"
                && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"_:@-".contains(&byte))
            {
                format!("${id}")
            } else {
                format!("[[{kind}:{}]]", id.replace('%', "%25").replace(']', "%5D"))
            };
            lines.push(format!("- {mention}"));
        }
    }
    let lines = lines.join("\n");
    if lines.len() + 2 >= MAX_DESCRIPTION_BYTES {
        return Err(ApiError::bad_request("task draft references exceed description size limit"));
    }
    Ok(lines)
}

fn invalid_output() -> ApiError {
    ApiError {
        status: StatusCode::BAD_GATEWAY,
        message: "model returned an invalid task draft; retry generation".into(),
    }
}

fn parse_output(
    output: &str,
    allow_children: bool,
) -> Result<AgentSchedulerTaskCreationDraft, ApiError> {
    if output.len() > MAX_TASK_CREATION_DRAFT_OUTPUT_BYTES {
        return Err(invalid_output());
    }
    let output = output.trim();
    let object = match output.split_once('\n') {
        Some((fence, body))
            if fence.trim_end().eq_ignore_ascii_case("```json") || fence.trim_end() == "```" =>
        {
            let (object, closing_fence) = body.rsplit_once('\n').ok_or_else(invalid_output)?;
            if closing_fence.trim() != "```" {
                return Err(invalid_output());
            }
            object
        }
        _ => output,
    };
    let mut draft: AgentSchedulerTaskCreationDraft =
        serde_json::from_str(object).map_err(|_| invalid_output())?;
    if !allow_children && !draft.children.is_empty() {
        return Err(invalid_output());
    }
    validate_node(&mut draft, 1, &mut 0).map_err(|()| invalid_output())?;
    Ok(draft)
}

pub(crate) fn validate_edited_tree(draft: &mut AgentSchedulerTaskCreationDraft) -> Result<(), ApiError> {
    validate_node(draft, 1, &mut 0)
        .map_err(|()| ApiError::bad_request("invalid task tree title, description, phase or size"))
}

fn validate_node(
    node: &mut AgentSchedulerTaskCreationDraft,
    depth: usize,
    count: &mut usize,
) -> Result<(), ()> {
    *count += 1;
    let title = node.title.trim();
    let description = node.description.trim();
    if depth > MAX_DEPTH
        || *count > MAX_NODES
        || title.is_empty()
        || title.chars().count() > MAX_TITLE_CHARS
        || title.chars().any(char::is_control)
        || description.is_empty()
        || description.len() > MAX_DESCRIPTION_BYTES
        || description.contains('\0')
        || node.subtask_phase.is_some_and(|phase| depth == 1 || phase == 0)
    {
        return Err(());
    }

    node.title = title.to_owned();
    node.description = description.to_owned();
    for child in &mut node.children {
        validate_node(child, depth + 1, count)?;
    }
    Ok(())
}

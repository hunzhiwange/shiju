use agent_provider::provider;
use serde_json::Value;
use std::collections::HashMap;

const MAX_TITLE_CHARS: usize = 50;

const CONTENT_TRUNCATE_CHARS: usize = 200;

const TITLE_TRUNCATE_KEEP: usize = 47;

const INTERNAL_TITLE_MODE: &str = "chat";

fn truncate_title_source(content: String) -> String {
    if content.chars().count() > CONTENT_TRUNCATE_CHARS {
        content.chars().take(CONTENT_TRUNCATE_CHARS).collect::<String>()
    } else {
        content
    }
}

pub fn first_response_source(content: &str) -> String {
    use session_text::strip_task_session_source_marker;

    let content = strip_task_session_source_marker(content);
    let text = match serde_json::from_str::<Vec<Value>>(&content) {
        Ok(blocks)
            if !blocks.is_empty()
                && blocks.iter().all(|block| {
                    matches!(
                        block["type"].as_str(),
                        Some(
                            "text" | "image" | "image_url" | "resource" | "resource_link" | "audio"
                        )
                    )
                }) =>
        {
            blocks
                .iter()
                .filter(|block| block["type"] == "text")
                .filter_map(|block| block["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n")
        }
        _ => content.into_owned(),
    };
    let (text, _) = agent_multimodal::parse_image_markers(&text);
    let text = text
        .lines()
        .filter(|line| !line.trim().starts_with("[Resource: "))
        .collect::<Vec<_>>()
        .join("\n");
    truncate_title_source(strip_task_session_source_marker(&text).trim().to_owned())
}

fn build_title_prompt(content: &str) -> String {
    format!(
        "Generate a concise title (max 50 characters) for this conversation. Only output the title, nothing else.\n\nUser message:\n{}",
        content
    )
}

fn apply_acp_agent_options(options: &mut HashMap<String, Value>, acp_agent: Option<&str>) {
    if let Some(agent) = acp_agent {
        options.insert("acp_test".to_string(), Value::Bool(true));
        options.insert("acp_agent".to_string(), Value::String(agent.to_string()));
    }
}

fn internal_title_profile(acp_agent: Option<&str>) -> llm_runtime::types::AgentInfo {
    let mut options = HashMap::new();
    apply_acp_agent_options(&mut options, acp_agent);

    if acp_agent.is_some() {
        options.extend([
            ("full_access".into(), Value::Bool(false)),
            ("acp_permission_mode".into(), serde_json::json!("deny-all")),
            ("acp_non_interactive_permissions".into(), serde_json::json!("deny")),
            ("acp_force_new_session".into(), Value::Bool(true)),
            ("acp_close_client_after_request".into(), Value::Bool(true)),
        ]);
    }

    llm_runtime::types::AgentInfo {
        name: "session-title".to_string(),
        mode: INTERNAL_TITLE_MODE.to_string(),
        prompt: None,
        top_p: None,
        options,
        permission: Default::default(),
    }
}

async fn stream_title(
    session_id: String,
    mut user: crate::message::UserInfo,
    model: provider::Model,
    prompt: String,
    acp_agent: Option<&str>,
) -> Result<String, llm_runtime::Error> {
    use std::sync::{Arc, Mutex};

    let output = Arc::new(Mutex::new(String::new()));
    let output_clone = Arc::clone(&output);
    let mut profile = internal_title_profile(acp_agent);

    tracing::info!(
        target: "vw_agent",
        session_id = %session_id,
        operation = "session_title",
        provider_id = %model.provider_id,
        model_id = %model.id,
        acp_test = acp_agent.is_some(),
        acp_agent = ?acp_agent,
        "starting internal session title generation"
    );

    if acp_agent.is_some() {
        let directory = agent_project::instance::directory();
        profile.options.insert("cwd".into(), Value::String(directory));
    }
    let session_id = format!("session-title:{}", uuid::Uuid::new_v4());
    user.session_id.clone_from(&session_id);

    Box::pin(llm_runtime::host::stream(
        llm_runtime::types::StreamInput {
            agent: profile,
            user,
            session_id,
            model,
            system: Vec::new(),
            abort: None,
            messages: vec![serde_json::json!({ "role": "user", "content": prompt })],
            small: true,
            tools: Default::default(),
            retries: 1,
            retry_in_caller: false,
        },
        move |event| {
            if let llm_runtime::StreamEvent::Delta(d) = event
                && let Ok(mut output) = output_clone.lock()
            {
                output.push_str(&d);
            }
        },
    ))
    .await?;

    Ok(output.lock().unwrap_or_else(|e| e.into_inner()).clone())
}

fn finalize_generated_title(output: &str) -> Result<String, String> {
    let title = output.trim().to_string();
    if title.is_empty() {
        return Err("Empty title generated".to_string());
    }

    if title.chars().count() > MAX_TITLE_CHARS {
        Ok(title.chars().take(TITLE_TRUNCATE_KEEP).collect::<String>() + "...")
    } else {
        Ok(title)
    }
}

pub async fn generate_from_content(
    session_id: String,
    content: String,
    preferred_model: Option<String>,
    acp_agent: Option<String>,
) -> Result<String, String> {
    let truncated = truncate_title_source(content);

    if truncated.trim().is_empty() {
        return Err("Empty title source".to_string());
    }

    let model = llm_runtime::prompt::resolve_model(preferred_model).await?;

    let output = stream_title(
        session_id.clone(),
        crate::message::UserInfo {
            id: "title_gen".to_string(),
            session_id,
            time: crate::message::UserTime {
                created: crate::session_lifecycle::now_ms(),
            },
            summary: None,
            agent: "session-title".to_string(),
            model: crate::message::ModelRef {
                provider_id: model.provider_id.clone(),
                model_id: model.id.clone(),
            },
            system: None,
            tools: None,
            variant: None,
        },
        model,
        build_title_prompt(&truncated),
        acp_agent.as_deref(),
    )
    .await
    .map_err(|e| format!("LLM stream error: {e}"))?;

    finalize_generated_title(&output)
}

pub async fn generate_message_title(
    session_id: &str,
    user: crate::message::UserInfo,
    content: String,
) -> Result<Option<String>, llm_runtime::Error> {
    let content = truncate_title_source(content);
    if content.trim().is_empty() {
        return Ok(None);
    }

    let model = match provider::get_small_model(&user.model.provider_id).await.map_err(|error| {
        llm_runtime::Error::Api(crate::message::AssistantError::Unknown {
            message: error.to_string(),
        })
    })? {
        Some(model) => Some(model),
        None => match provider::get_model(&user.model.provider_id, &user.model.model_id).await {
            Ok(model) => Some(model),
            Err(provider::CatalogError::ModelNotFound(_)) => None,
            Err(error) => {
                return Err(llm_runtime::Error::Api(
                    crate::message::AssistantError::Unknown { message: error.to_string() },
                ));
            }
        },
    };
    let Some(model) = model else { return Ok(None) };

    let output =
        stream_title(session_id.to_string(), user, model, build_title_prompt(&content), None)
            .await?;
    let title = output.trim();
    Ok((!title.is_empty()).then(|| title.to_string()))
}
#[cfg(test)]
#[path = "title_tests.rs"]
mod title_tests;

#[cfg(not(target_arch = "wasm32"))]
pub async fn generate_first_response_title(
    tenant: vw_api_transport::TenantScope,
    context: agent_project::instance::Context,
    session_id: String,
    preview: String,
    preferred_model: Option<String>,
) {
    session_store::ui_store::with_tenant_scope(tenant.clone(), async move {
        let project_id = context.project.id.clone();
        let generate = agent_project::instance::provide_context(
            context,
            Box::pin(generate_from_content(session_id.clone(), preview, preferred_model, None)),
        );
        let title = match tokio::time::timeout(std::time::Duration::from_secs(30), generate).await {
            Ok(Ok(title)) => title,
            Ok(Err(_)) => {
                tracing::warn!(%session_id, "failed to generate first response title");
                return;
            }
            Err(_) => {
                tracing::warn!(%session_id, "first response title generation timed out");
                return;
            }
        };
        let result = agent_database::run_isolated(move || {
            session_store::ui_store::set_first_response_title(&tenant, &project_id, &session_id, &title)
        })
        .await;
        if let Err(error) = result.and_then(|result| result) {
            tracing::warn!(%error, "failed to persist first response title");
        }
    })
    .await;
}

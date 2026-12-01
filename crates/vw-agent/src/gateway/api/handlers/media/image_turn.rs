//! Execute an explicitly selected image-understanding model for one chat turn.

use agent_gateway::api::media::{
    MAX_MEDIA_TEXT_BYTES, MEDIA_MODEL_SELECTION_OPTION, MediaModelSelection, MediaSessionQuery,
};
use agent_multimodal::{MultimodalError, materialize_image_reference, parse_image_markers};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use session_engine::{processor_clock::now_ms, processor_events::StreamEvent};
use session_port::llm_raw::LlmRawArtifact;

use super::{
    Code, Identity, MediaFile, MediaModel, MediaOperation, WORKERS, deployments, validate_inputs,
};
use vw_api_transport::TenantScope;

pub(super) async fn models(
    tenant: TenantScope,
    directory: Option<String>,
) -> Result<Vec<MediaModel>, Code> {
    crate::session::ui_store::with_tenant_scope(tenant, async move {
        match directory {
            Some(directory) => crate::gateway::instance::with_instance(directory, || {
                Box::pin(async { Ok(configured_models().await) })
            })
            .await
            .map_err(|_| Code::Unavailable)?,
            None => configured_models().await,
        }
    })
    .await
}

async fn configured_models() -> Result<Vec<MediaModel>, Code> {
    use crate::provider::provider;
    provider::ensure_host();
    let providers =
        provider::list_without_account_discovery().await.map_err(|_| Code::Unavailable)?;
    let mut models = Vec::new();
    for (provider_id, provider) in providers {
        let connected = provider.key.as_deref().is_some_and(|key| !key.trim().is_empty())
            || provider
                .env
                .iter()
                .any(|name| agent_env::get(name).is_some_and(|key| !key.trim().is_empty()));
        if !connected {
            continue;
        }
        for (model_id, model) in provider.models {
            if let Some(deployment_id) = vision_deployment_id(&provider_id, &model) {
                models.push(MediaModel {
                    deployment_id,
                    model_id,
                    display_name: model.name,
                    operations: vec![MediaOperation::ImageUnderstand],
                });
            }
        }
    }
    models.sort_by(|a, b| (&a.deployment_id, &a.model_id).cmp(&(&b.deployment_id, &b.model_id)));
    Ok(models)
}

fn vision_deployment_id(provider: &str, model: &model_types::Model) -> Option<String> {
    if !model.capabilities.input.image
        || model.provider_id != provider
        || !matches!(
            model.api.adapter.as_str(),
            "openai" | "openai-compatible" | "openai-responses"
        )
        || model.api.protocols.as_ref().is_some_and(Vec::is_empty)
        || model.headers.keys().any(|key| !key.eq_ignore_ascii_case("user-agent"))
    {
        return None;
    }
    let base = llm_runtime::aisdk::media::deployment_url(&model.api.url)?;
    Some(deployments::deployment_id(provider, &base))
}

pub(in crate::gateway::api::handlers) fn selection(
    options: &Value,
) -> Option<Result<MediaModelSelection, Code>> {
    let value = options.get(MEDIA_MODEL_SELECTION_OPTION)?;
    if value.get("operation") != Some(&json!(MediaOperation::ImageUnderstand)) {
        return None;
    }
    Some(
        serde_json::from_value::<MediaModelSelection>(value.clone())
            .map_err(|_| Code::InvalidRequest)
            .and_then(|selection| {
                selection.validate()?;
                Ok(selection)
            }),
    )
}

pub(in crate::gateway::api::handlers) fn run(
    selection: Result<MediaModelSelection, Code>,
    request: &crate::session::processor::Request,
    mut emit: impl FnMut(StreamEvent) -> bool,
) {
    if let Err(error) = execute_turn(selection, request, &mut emit) {
        emit(StreamEvent::Error(error));
    }
}

fn execute_turn(
    selection: Result<MediaModelSelection, Code>,
    request: &crate::session::processor::Request,
    emit: &mut impl FnMut(StreamEvent) -> bool,
) -> Result<(), String> {
    let selection = selection.map_err(|code| code.message())?;
    if session_engine::helpers::is_acp_request(&request.options)
        || request.options.get("desktop_resume_history_only").and_then(Value::as_bool) == Some(true)
        || !request.persist_app_session_artifacts
    {
        return Err(Code::InvalidRequest.message().into());
    }
    let turn_id = request.assistant_message_id.as_ref().ok_or(Code::InvalidRequest.message())?;
    let context = crate::tools::current_tool_use_context().ok_or(Code::Unauthorized.message())?;
    if context.session() != request.session.as_str() {
        return Err(Code::Forbidden.message().into());
    }
    let (identity, runtime) =
        Identity::from_tool_context(&context).map_err(|code| code.message())?;
    let (prompt, sources) = parse_image_markers(&request.query);
    if sources.is_empty() {
        return Err("请先添加要分析的图片。".into());
    }
    let cancel = request.abort_token.clone().unwrap_or_default();
    let created_ms = now_ms();
    let (model, output) = runtime
        .block_on(async {
            tokio::select! {
                biased;
                () = cancel.cancelled() => Err(Code::Conflict),
                result = understand(identity, &request.session, selection, &prompt, &sources) => result,
            }
        })
        .map_err(|code| code.message())?;

    let usage = session_port::ui_types::TokenUsage::default();
    // Keep an inspectable trajectory without persisting the provider-bound image bytes.
    let raw = LlmRawArtifact::from_full_raw_rounds(
        turn_id.as_str(),
        &[json!({
            "session_id": request.session,
            "step_index": 0,
            "model": model,
            "system": [],
            "request": { "tools": [], "config": { "operation": MediaOperation::ImageUnderstand } },
            "messages": [{ "role": "user", "content": prompt, "image_count": sources.len() }],
            "message_sources": [null],
            "output": { "text": output, "finish_reason": "stop" },
        })],
    )
    .map_err(|_| Code::Unavailable.message())?;
    if emit(StreamEvent::StepStart { step_index: 0, created_ms, model: Some(model.clone()) })
        && emit(StreamEvent::Delta(output))
        && emit(StreamEvent::LlmRawArtifact(Box::new(raw)))
        && emit(StreamEvent::StepFinish {
            step_index: 0,
            finished_ms: now_ms(),
            usage: usage.clone(),
            finish_reason: Some("stop".into()),
            model: Some(model),
        })
    {
        emit(StreamEvent::Done(usage));
    }
    Ok(())
}

async fn understand(
    identity: Identity,
    session: &str,
    selection: MediaModelSelection,
    prompt: &str,
    sources: &[String],
) -> Result<(String, String), Code> {
    let _worker = WORKERS.try_acquire().map_err(|_| Code::Backpressure)?;
    let context = identity.session(MediaSessionQuery { session_id: session.into() }).await?;
    let directory = std::path::Path::new(&context.directory);
    let config = crate::config::get_project_for_tenant(&identity.tenant, directory)
        .await
        .map_err(|_| Code::Unavailable)?;
    let (max_images, _) = config.multimodal.effective_limits();
    if sources.len() > max_images || prompt.len() > MAX_MEDIA_TEXT_BYTES {
        return Err(Code::PayloadTooLarge);
    }

    let mut files = Vec::with_capacity(sources.len());
    for source in sources {
        let image = materialize_image_reference(source, &config.multimodal, sources.len())
            .await
            .map_err(|error| match error.downcast_ref::<MultimodalError>() {
                Some(MultimodalError::ImageTooLarge { .. }) => Code::PayloadTooLarge,
                Some(MultimodalError::RemoteFetchDisabled { .. }) => Code::Forbidden,
                Some(MultimodalError::ImageSourceNotFound { .. }) => Code::NotFound,
                _ => Code::UnsupportedMedia,
            })?;
        files.push(MediaFile { mime: image.model_input_mime, bytes: image.model_input_bytes });
    }
    validate_inputs(selection.operation, (!prompt.is_empty()).then_some(prompt), &files)?;
    let mut content = prompt.to_owned();
    for file in files {
        use std::fmt::Write;
        write!(content, "\n[IMAGE:data:{};base64,{}]", file.mime, STANDARD.encode(file.bytes))
            .map_err(|_| Code::Unavailable)?;
    }
    let session = session.to_owned();
    let response = crate::session::ui_store::with_tenant_scope(
        identity.tenant,
        crate::gateway::instance::with_instance(context.directory, move || {
            Box::pin(async move { Ok(run_vision(session, selection, content).await) })
        }),
    )
    .await
    .map_err(|_| Code::Unavailable)?;
    response
}

async fn run_vision(
    session: String,
    selection: MediaModelSelection,
    content: String,
) -> Result<(String, String), Code> {
    use crate::session::llm::{self, AgentInfo, StreamEvent, StreamInput};
    use std::sync::Arc;

    let (provider, _) = selection.deployment_id.rsplit_once(':').ok_or(Code::InvalidRequest)?;
    let model = crate::provider::provider::get_model(provider, &selection.model_id)
        .await
        .map_err(|_| Code::Forbidden)?;
    if vision_deployment_id(provider, &model).as_deref() != Some(selection.deployment_id.as_str()) {
        return Err(Code::Forbidden);
    }
    let model_ref = format!("{provider}/{}", selection.model_id);
    let input = StreamInput {
        user: llm_runtime::prompt::dummy_user(&session, &model),
        session_id: session,
        model,
        agent: AgentInfo {
            name: "main".into(),
            mode: "main".into(),
            prompt: Some(String::new()),
            temperature: None,
            top_p: None,
            options: Default::default(),
            permission: Default::default(),
        },
        system: Vec::new(),
        abort: None,
        messages: vec![json!({ "role": "user", "content": content })],
        small: false,
        tools: Default::default(),
        retries: 0,
        retry_in_caller: true,
    };
    let output = Arc::new(parking_lot::Mutex::new((String::new(), false)));
    let collected = Arc::clone(&output);
    llm::stream(input, move |event| {
        let mut result = collected.lock();
        match event {
            StreamEvent::Delta(delta) if !result.1 => {
                if delta.len() > MAX_MEDIA_TEXT_BYTES - result.0.len() {
                    result.1 = true;
                } else {
                    result.0.push_str(&delta);
                }
            }
            StreamEvent::Error(_) | StreamEvent::ToolCalls(_) => result.1 = true,
            _ => {}
        }
    })
    .await
    .map_err(|_| Code::UpstreamFailed)?;
    let (output, failed) = std::mem::take(&mut *output.lock());
    if failed || output.trim().is_empty() {
        return Err(Code::UpstreamFailed);
    }
    Ok((model_ref, output))
}

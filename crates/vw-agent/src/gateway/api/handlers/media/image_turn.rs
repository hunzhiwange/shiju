use std::borrow::Cow;

use agent_gateway::api::media::{
    IMAGE_EDIT_OPTION, IMAGE_GENERATION_AUTO_OPTION, ImageEditTurn, MAX_MEDIA_TEXT_BYTES,
    MEDIA_MODEL_SELECTION_OPTION, MEDIA_WORKFLOW_OPERATION_OPTION, MediaJob, MediaModelSelection,
    MediaSessionQuery, VIDEO_UNDERSTANDING_AUTO_OPTION,
};
use agent_multimodal::{MultimodalError, materialize_image_reference, parse_image_markers};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use session_engine::{processor_clock::now_ms, processor_events::StreamEvent};
use session_port::{ToolCallStatus, ToolEvent, ToolEventKind, llm_raw::LlmRawArtifact};

use super::{
    Code, Identity, MediaFile, MediaModel, MediaOperation, ToolSubmission, WORKERS, deployments,
    submit_for_context, validate_inputs,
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
        || !model.capabilities.output.text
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

pub(in crate::gateway::api::handlers) enum ImageTurn {
    Generate {
        operation: MediaOperation,
        model: Option<MediaModelSelection>,
        asset_id: Option<String>,
    },
    Understand(MediaModelSelection),
    UnderstandVideo(Option<MediaModelSelection>),
    Transcribe(MediaModelSelection),
}

fn supports_media_tools(model: &model_types::Model) -> bool {
    model.capabilities.input.text
        && model.capabilities.output.text
        && model.capabilities.toolcall
        && !model
            .capabilities
            .catalog_execution
            .as_ref()
            .is_some_and(|evidence| evidence.tool_calls_unsupported)
        && !crate::session::llm::is_acp_model(model)
        && !deployments::has_dedicated_media_endpoint(model)
}

async fn can_plan(reference: &str) -> bool {
    let Some((provider, id)) = reference.split_once('/') else { return false };
    crate::provider::provider::get_model(provider, id)
        .await
        .is_ok_and(|model| supports_media_tools(&model))
}

pub(in crate::gateway::api::handlers) async fn repair_native_media_model(
    locked: Option<&str>,
    requested: Option<&str>,
    has_image: bool,
) -> Option<gateway_session::stream_host::NativeMediaRouting> {
    let requested_media = match requested {
        Some(model) => deployments::legacy_selection(model, has_image).await,
        None => None,
    };
    let locked_media = match locked {
        Some(model) if Some(model) == requested => requested_media.clone(),
        Some(model) => deployments::legacy_selection(model, has_image).await,
        None => None,
    };
    let selection = requested_media.clone().or_else(|| locked_media.clone())?;
    let mut planner = None;
    for reference in
        [locked.filter(|_| locked_media.is_none()), requested.filter(|_| requested_media.is_none())]
            .into_iter()
            .flatten()
    {
        if can_plan(reference).await {
            planner = Some(reference.to_owned());
            break;
        }
    }
    if planner.is_none()
        && let Ok(default) = crate::provider::provider::default_model().await
    {
        let reference = format!("{}/{}", default.provider_id, default.model_id);
        if can_plan(&reference).await {
            planner = Some(reference);
        }
    }
    if planner.is_none()
        && let Ok(providers) = crate::provider::provider::list_for_execution(None).await
    {
        planner = model_types::sort(
            providers
                .into_values()
                .flat_map(|info| info.models.into_values())
                .filter(supports_media_tools)
                .collect(),
        )
        .first()
        .map(|model| format!("{}/{}", model.provider_id, model.id));
    }
    let workflow = planner.is_some();
    let model = planner
        .or_else(|| locked.filter(|_| locked_media.is_some()).map(str::to_owned))
        .or_else(|| requested.map(str::to_owned))?;
    Some(gateway_session::stream_host::NativeMediaRouting { model, selection, workflow })
}

pub(in crate::gateway::api::handlers) fn selection(
    options: &Value,
    query: &str,
) -> Option<Result<ImageTurn, Code>> {
    if let Some(auto) = options.get(VIDEO_UNDERSTANDING_AUTO_OPTION) {
        return Some(
            if auto.as_bool() == Some(true)
                && options.get(MEDIA_MODEL_SELECTION_OPTION).is_none()
                && options.get(IMAGE_EDIT_OPTION).is_none()
                && options.get(IMAGE_GENERATION_AUTO_OPTION).is_none()
            {
                Ok(ImageTurn::UnderstandVideo(None))
            } else {
                Err(Code::InvalidRequest)
            },
        );
    }
    if let Some(edit) = options.get(IMAGE_EDIT_OPTION) {
        return Some((|| {
            if options.get(MEDIA_MODEL_SELECTION_OPTION).is_some()
                || options.get(IMAGE_GENERATION_AUTO_OPTION).is_some()
            {
                return Err(Code::InvalidRequest);
            }
            let edit: ImageEditTurn =
                serde_json::from_value(edit.clone()).map_err(|_| Code::InvalidRequest)?;
            edit.validate()?;
            Ok(ImageTurn::Generate {
                operation: MediaOperation::ImageEdit,
                model: edit.model,
                asset_id: Some(edit.asset_id),
            })
        })());
    }
    if let Some(auto) = options.get(IMAGE_GENERATION_AUTO_OPTION) {
        return Some(
            if auto.as_bool() == Some(true) && options.get(MEDIA_MODEL_SELECTION_OPTION).is_none() {
                Ok(ImageTurn::Generate {
                    operation: MediaOperation::ImageGenerate,
                    model: None,
                    asset_id: None,
                })
            } else {
                Err(Code::InvalidRequest)
            },
        );
    }
    let value = options.get(MEDIA_MODEL_SELECTION_OPTION)?;
    match value.get("operation").and_then(Value::as_str) {
        Some(
            "image_generate" | "image_understand" | "video_understand" | "speech_synthesize"
            | "audio_transcribe",
        ) => {}
        Some("video_generate") if !has_attachment_markers(query) => {}
        _ => return None,
    }
    Some(
        serde_json::from_value::<MediaModelSelection>(value.clone())
            .map_err(|_| Code::InvalidRequest)
            .and_then(|selection| {
                selection.validate()?;
                Ok(match selection.operation {
                    MediaOperation::ImageGenerate
                    | MediaOperation::VideoGenerate
                    | MediaOperation::SpeechSynthesize => ImageTurn::Generate {
                        operation: selection.operation,
                        model: Some(selection),
                        asset_id: None,
                    },
                    MediaOperation::AudioTranscribe => ImageTurn::Transcribe(selection),
                    MediaOperation::VideoUnderstand => ImageTurn::UnderstandVideo(Some(selection)),
                    _ => ImageTurn::Understand(selection),
                })
            }),
    )
}

pub(in crate::gateway::api::handlers) fn chat_workflow(
    request: &mut crate::session::processor::Request,
) -> Result<Option<String>, Code> {
    let Some(value) = request.options.get(MEDIA_WORKFLOW_OPERATION_OPTION) else {
        return Ok(None);
    };
    let operation: MediaOperation =
        serde_json::from_value(value.clone()).map_err(|_| Code::InvalidRequest)?;
    if !operation.runs_in_chat_workflow()
        || session_engine::helpers::is_acp_request(&request.options)
        || !request.persist_app_session_artifacts
        || request.options["desktop_resume_history_only"].as_bool() == Some(true)
    {
        return Err(Code::InvalidRequest);
    }
    let context = crate::tools::current_tool_use_context().ok_or(Code::Unauthorized)?;
    if context.session() != request.session.as_str() {
        return Err(Code::Forbidden);
    }
    Identity::from_tool_context(&context)?;

    let mut source = String::new();
    if let Some(edit) = request.options.get(IMAGE_EDIT_OPTION) {
        if operation != MediaOperation::ImageEdit
            || request.options.get(MEDIA_MODEL_SELECTION_OPTION).is_some()
        {
            return Err(Code::InvalidRequest);
        }
        let edit: ImageEditTurn =
            serde_json::from_value(edit.clone()).map_err(|_| Code::InvalidRequest)?;
        edit.validate()?;
        source = format!(" Use asset_ids: [{}] as the source image.", json!(edit.asset_id));
        if let Some(model) = edit.model {
            request.options[MEDIA_MODEL_SELECTION_OPTION] = json!(model);
        }
    }
    if let Some(selection) = request.options.get(MEDIA_MODEL_SELECTION_OPTION) {
        let selection: MediaModelSelection =
            serde_json::from_value(selection.clone()).map_err(|_| Code::InvalidRequest)?;
        selection.validate()?;
        if selection.operation != operation {
            return Err(Code::InvalidRequest);
        }
    }
    let (_, images) = parse_image_markers(&request.query);
    if !images.is_empty() && source.is_empty() {
        source = format!(
            " There are {} image attachments in the current message. Use attachment_index (starting at 1) when the task references one.",
            images.len()
        );
    }
    Ok(Some(format!(
        "The user selected the media workflow {} for the current message.{source} Use media_submit for the requested output count. Use media_status with wait_seconds and the returned job IDs until the requested results are ready, unless the user asks to run in the background. Summarize the actual outcome in the user's language.",
        json!(operation)
    )))
}

pub(in crate::gateway::api::handlers) fn run(
    selection: Result<ImageTurn, Code>,
    request: &crate::session::processor::Request,
    mut emit: impl FnMut(StreamEvent) -> bool,
) {
    if let Err(error) = execute_turn(selection, request, &mut emit) {
        emit(StreamEvent::Error(error));
    }
}

fn execute_turn(
    selection: Result<ImageTurn, Code>,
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
    let selection = match selection {
        ImageTurn::Generate { operation, model, asset_id } => {
            if let Some(security) = context.security() {
                security
                    .enforce_tool_operation(
                        agent_security::policy::ToolOperation::Act,
                        "media_submit",
                    )
                    .map_err(|_| Code::Forbidden.message())?;
            }
            let started_ms = now_ms();
            let job = runtime
                .block_on(generate(&context, request, turn_id, operation, model, asset_id))
                .map_err(|code| code.message())?;
            emit_generation_submission(job, started_ms, emit);
            return Ok(());
        }
        ImageTurn::Understand(selection) => selection,
        ImageTurn::UnderstandVideo(selection) => {
            if let Some(security) = context.security() {
                security
                    .enforce_tool_operation(
                        agent_security::policy::ToolOperation::Act,
                        "media_submit",
                    )
                    .map_err(|_| Code::Forbidden.message())?;
            }
            return super::video_turn::run(identity, runtime, selection, request, turn_id, emit);
        }
        ImageTurn::Transcribe(selection) => {
            if let Some(security) = context.security() {
                security
                    .enforce_tool_operation(
                        agent_security::policy::ToolOperation::Act,
                        "media_submit",
                    )
                    .map_err(|_| Code::Forbidden.message())?;
            }
            return super::transcription::run(identity, runtime, selection, request, turn_id, emit);
        }
    };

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

async fn generate(
    context: &crate::tools::ToolUseContext,
    request: &crate::session::processor::Request,
    turn_id: &str,
    operation: MediaOperation,
    selection: Option<MediaModelSelection>,
    asset_id: Option<String>,
) -> Result<MediaJob, Code> {
    use sha2::{Digest, Sha256};

    let prompt = if operation == MediaOperation::SpeechSynthesize {
        speech_text(&request.query)
    } else {
        Cow::Borrowed(request.query.trim())
    };
    if prompt.len() > MAX_MEDIA_TEXT_BYTES {
        return Err(Code::PayloadTooLarge);
    }
    if has_attachment_markers(&prompt) {
        return Err(Code::UnsupportedMedia);
    }
    if prompt.is_empty() {
        return Err(Code::InvalidRequest);
    }
    if request.abort_token.as_ref().is_some_and(|token| token.is_cancelled()) {
        return Err(Code::Conflict);
    }

    let mut hash = Sha256::new();
    let domain = match operation {
        MediaOperation::ImageGenerate => "shiju:image-generation-turn:v1",
        MediaOperation::ImageEdit => "shiju:image-edit-turn:v1",
        MediaOperation::VideoGenerate => "shiju:video-generation-turn:v1",
        MediaOperation::SpeechSynthesize => "shiju:speech-synthesis-turn:v1",
        _ => return Err(Code::InvalidRequest),
    };
    hash.update(domain.as_bytes());
    hash.update(turn_id.as_bytes());
    let digest = hash.finalize();
    let request_id =
        uuid::Builder::from_random_bytes(digest[..16].try_into().expect("hash prefix is 16 bytes"))
            .into_uuid();
    let (deployment_id, model_id) = selection.map_or((None, None), |selection| {
        (Some(selection.deployment_id), Some(selection.model_id))
    });
    submit_for_context(
        context,
        request.model.as_deref().and_then(|model| model.split_once('/')),
        ToolSubmission {
            request_id,
            operation,
            deployment_id,
            model_id,
            text: Some(prompt.into_owned()),
            asset_ids: asset_id.into_iter().collect(),
            attachment_index: None,
        },
    )
    .await
}

fn has_attachment_markers(query: &str) -> bool {
    query.contains("[IMAGE:") || query.contains("[DOCUMENT:")
}

fn speech_text(query: &str) -> Cow<'_, str> {
    let query = query.trim();
    let heading = [
        "请把下面这段文字合成为语音：",
        "請將以下文字轉成語音：",
        "Turn the following text into speech:",
    ]
    .into_iter()
    .filter_map(|heading| {
        query
            .match_indices(heading)
            .find(|(start, _)| *start == 0 || query[..*start].ends_with('\n'))
    })
    .min_by_key(|(start, _)| *start);
    let Some((start, heading)) = heading else {
        return query.into();
    };
    let before = query[..start].trim_end();
    let after = query[start + heading.len()..].trim();
    match (before, after) {
        ("", text) | (text, "") => text.into(),
        _ => format!("{before}\n{after}").into(),
    }
}

fn emit_generation_submission(
    job: MediaJob,
    started_ms: u64,
    emit: &mut impl FnMut(StreamEvent) -> bool,
) {
    let usage = session_port::ui_types::TokenUsage::default();
    let submitted_ms = now_ms();
    let event = ToolEvent {
        call_id: job.id.to_string(),
        name: tool_assembly::ids::MEDIA_SUBMIT_TOOL_ID.into(),
        kind: ToolEventKind::Complete,
        status: ToolCallStatus::Completed,
        occurred_ms: submitted_ms,
        payload: json!({
            "metadata": {
                "media_job": { "id": job.id, "operation": job.operation, "session_id": job.session_id },
            },
            "output": json!({ "id": job.id, "operation": job.operation }).to_string(),
        }),
    };
    if emit(StreamEvent::StepStart { step_index: 0, created_ms: started_ms, model: None })
        && emit(StreamEvent::Tool(event))
        && emit(StreamEvent::StepFinish {
            step_index: 0,
            finished_ms: submitted_ms,
            usage: usage.clone(),
            finish_reason: Some("media".into()),
            model: None,
        })
    {
        emit(StreamEvent::Done(usage));
    }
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

pub(super) async fn run_vision(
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

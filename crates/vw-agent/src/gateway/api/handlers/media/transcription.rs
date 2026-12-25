use std::path::Path;

use agent_gateway::api::media::{MediaModelSelection, MediaSessionQuery};
use app_models::media_capabilities::MediaCapability;
use session_engine::{processor_clock::now_ms, processor_events::StreamEvent};

use super::{
    Code, Identity, MediaFile, MediaOperation, WORKERS, attachment, deployments, failure_code,
    frames,
};

pub(super) fn run(
    identity: Identity,
    runtime: &tokio::runtime::Handle,
    selection: MediaModelSelection,
    request: &crate::session::processor::Request,
    turn_id: &str,
    emit: &mut impl FnMut(StreamEvent) -> bool,
) -> Result<(), String> {
    let cancel = request.abort_token.clone().unwrap_or_default();
    let _worker = WORKERS.try_acquire().map_err(|_| Code::Backpressure.message())?;
    let (route, directory) = runtime
        .block_on(async {
            tokio::select! {
                biased;
                () = cancel.cancelled() => Err(Code::Conflict),
                result = resolve_route(&identity, &request.session, selection) => result,
            }
        })
        .map_err(|code| code.message())?;

    let model = format!("{}/{}", route.provider_id, route.model.model_id);
    if !emit(StreamEvent::StepStart {
        step_index: 0,
        created_ms: now_ms(),
        model: Some(model.clone()),
    }) {
        return Ok(());
    }
    let text = runtime.block_on(async {
        let work = async {
            let (_, source) = attachment::parse(&request.query)?;
            let source =
                attachment::resolve_path(&identity, Path::new(&directory), &source).await?;
            let file = read_audio(&identity, &source).await?;
            let output = route
                .endpoint
                .execute(None, vec![file], &cancel, |_| {})
                .await
                .map_err(failure_code)?;
            output.text.ok_or(Code::UpstreamFailed)
        };
        tokio::select! {
            biased;
            () = cancel.cancelled() => Err(Code::Conflict),
            result = work => result,
        }
    });
    attachment::emit_result(
        &request.session,
        turn_id,
        model,
        MediaOperation::AudioTranscribe,
        text,
        &cancel,
        emit,
    )
}

async fn resolve_route(
    identity: &Identity,
    session: &str,
    selection: MediaModelSelection,
) -> Result<(deployments::Route, String), Code> {
    let context = identity.session(MediaSessionQuery { session_id: session.into() }).await?;
    let selected = (selection.deployment_id.clone(), selection.model_id.clone());
    let mut routes =
        deployments::routes(identity.tenant.clone(), context.directory.clone(), Some(selected))
            .await?;
    routes.retain(|route| route.capability == MediaCapability::FileAsr);
    let (route, _) = deployments::select(
        routes,
        MediaOperation::AudioTranscribe,
        true,
        Some(&selection.deployment_id),
        Some(&selection.model_id),
    )?;
    Ok((route, context.directory))
}

async fn read_audio(identity: &Identity, path: &Path) -> Result<MediaFile, Code> {
    #[cfg(not(target_os = "macos"))]
    let _ = identity;
    let extension =
        path.extension().and_then(|value| value.to_str()).ok_or(Code::UnsupportedMedia)?;
    let mime = match extension.to_ascii_lowercase().as_str() {
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "flac" => "audio/flac",
        "webm" | "weba" => "audio/webm",
        "mpeg" | "mpg" => "video/mpeg",
        "mov" | "mp4" | "m4a" => {
            if let Some(ffmpeg) = deployments::frame_extractor() {
                return frames::extract_transcription_audio(&ffmpeg, path).await;
            }
            #[cfg(target_os = "macos")]
            if identity.principal() == super::native_media_principal() {
                return frames::extract_macos_transcription_audio(path, extension).await;
            }
            tracing::warn!(
                "Transcription audio extraction requires a configured FFmpeg executable"
            );
            return Err(Code::Unavailable);
        }
        _ => return Err(Code::UnsupportedMedia),
    };
    let bytes = attachment::read(path).await?;
    Ok(MediaFile { mime: mime.into(), bytes })
}

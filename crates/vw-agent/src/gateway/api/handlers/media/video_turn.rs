//! Analyze a video attachment in its chat turn using a gateway media route.

use std::path::Path;

use agent_gateway::api::media::{MAX_MEDIA_TEXT_BYTES, MediaModelSelection, MediaSessionQuery};
use session_engine::{processor_clock::now_ms, processor_events::StreamEvent};

use super::{
    Code, Identity, MediaFile, MediaOperation, WORKERS, attachment, deployments, execute_media,
    failure_code, frames, select_context_route,
};

pub(super) fn run(
    identity: Identity,
    runtime: &tokio::runtime::Handle,
    selection: Option<MediaModelSelection>,
    request: &crate::session::processor::Request,
    turn_id: &str,
    emit: &mut impl FnMut(StreamEvent) -> bool,
) -> Result<(), String> {
    let operation = MediaOperation::VideoUnderstand;
    let (prompt, source) = attachment::parse(&request.query).map_err(|code| code.message())?;
    if prompt.len() > MAX_MEDIA_TEXT_BYTES {
        return Err(Code::PayloadTooLarge.message().into());
    }
    let cancel = request.abort_token.clone().unwrap_or_default();
    let _worker = WORKERS.try_acquire().map_err(|_| Code::Backpressure.message())?;
    let (route, asr, context) = runtime
        .block_on(async {
            let resolve = async {
                let context = identity
                    .session(MediaSessionQuery { session_id: request.session.clone() })
                    .await?;
                let selected = selection.map_or((None, None), |selection| {
                    (Some(selection.deployment_id), Some(selection.model_id))
                });
                let preferred = request.model.as_deref().and_then(|model| model.split_once('/'));
                let (route, asr) =
                    select_context_route(&identity, &context, operation, true, selected, preferred)
                        .await?;
                let asr = asr
                    .map(|route| {
                        deployments::frame_extractor()
                            .map(|extractor| (route, extractor))
                            .ok_or(Code::Unavailable)
                    })
                    .transpose()?;
                Ok((route, asr, context))
            };
            tokio::select! {
                biased;
                () = cancel.cancelled() => Err(Code::Conflict),
                result = resolve => result,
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
            let path =
                attachment::resolve_path(&identity, Path::new(&context.directory), &source).await?;
            let bytes = attachment::read(&path).await?;
            let mime = match frames::video_mime(&bytes) {
                Some("video/mp4")
                    if source.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("mov")) =>
                {
                    "video/quicktime"
                }
                Some(mime) => mime,
                None => return Err(Code::UnsupportedMedia),
            };
            let file = MediaFile { mime: mime.into(), bytes };
            let text = (!prompt.is_empty()).then(|| prompt.to_owned());
            let output = execute_media(text, vec![file], route, asr, &cancel, |_| {})
                .await?
                .map_err(failure_code)?;
            output.text.ok_or(Code::UpstreamFailed)
        };
        tokio::select! {
            biased;
            () = cancel.cancelled() => Err(Code::Conflict),
            result = work => result,
        }
    });
    attachment::emit_result(&request.session, turn_id, model, operation, text, &cancel, emit)
}

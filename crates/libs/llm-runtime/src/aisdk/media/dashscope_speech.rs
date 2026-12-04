//! CosyVoice HTTP speech synthesis using the inline audio in its SSE response.

use base64::{Engine, engine::general_purpose::STANDARD};
use reqwest::header::{ACCEPT, CONTENT_TYPE};
use serde_json::{Value, json};

use super::{MAX_AUDIO, MAX_TEXT, MediaEndpoint, MediaFailure, MediaOutput, file_output};

const MAX_STREAM_BYTES: usize = MAX_AUDIO.div_ceil(3) * 4 + 4 * 1024 * 1024;

pub(super) fn default_voice(model: &str) -> Option<&'static str> {
    match model {
        "cosyvoice-v3-flash" | "cosyvoice-v3-plus" => Some("longanyang"),
        "cosyvoice-v2" => Some("longxiaochun_v2"),
        _ => None,
    }
}

impl MediaEndpoint {
    pub(super) async fn synthesize_dashscope_speech(
        &self,
        text: String,
    ) -> Result<MediaOutput, MediaFailure> {
        if text.trim().is_empty() || text.len() > MAX_TEXT {
            return Err(MediaFailure::InvalidInput);
        }
        let voice = self.voice.as_deref().ok_or(MediaFailure::Unsupported)?;
        let mut url = self.base.clone();
        url.path_segments_mut().map_err(|_| MediaFailure::Unsupported)?.pop_if_empty().extend([
            "api",
            "v1",
            "services",
            "audio",
            "tts",
            "SpeechSynthesizer",
        ]);
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .build()
            .map_err(|_| MediaFailure::Upstream)?;
        let mut response = client
            .post(url)
            .bearer_auth(&self.bearer)
            .header(ACCEPT, "text/event-stream")
            .header(CONTENT_TYPE, "application/json")
            .header("X-DashScope-SSE", "enable")
            .body(
                json!({
                    "model": self.model,
                    "input": { "text": text, "voice": voice, "format": "mp3" },
                })
                .to_string(),
            )
            .send()
            .await
            .map_err(|_| MediaFailure::SubmissionUnknown)?;
        let event_stream = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next())
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("text/event-stream"));
        if !response.status().is_success() || !event_stream {
            return Err(MediaFailure::Upstream);
        }

        let mut audio = Vec::new();
        let mut line = Vec::new();
        let mut received = 0;
        while let Some(chunk) = response.chunk().await.map_err(|_| MediaFailure::Upstream)? {
            if chunk.len() > MAX_STREAM_BYTES - received {
                return Err(MediaFailure::TooLarge);
            }
            received += chunk.len();
            for part in chunk.split_inclusive(|byte| *byte == b'\n') {
                line.extend_from_slice(part);
                if part.ends_with(b"\n") {
                    if append_event(&line, &mut audio)? {
                        return Ok(file_output("audio/mpeg", audio));
                    }
                    line.clear();
                }
            }
        }
        Err(MediaFailure::Upstream)
    }
}

fn append_event(line: &[u8], audio: &mut Vec<u8>) -> Result<bool, MediaFailure> {
    let Some(data) = line.strip_prefix(b"data:") else { return Ok(false) };
    let event: Value = serde_json::from_slice(data).map_err(|_| MediaFailure::Upstream)?;
    if event.get("code").is_some_and(|code| !code.is_null()) {
        return Err(MediaFailure::Upstream);
    }
    let output = event.get("output").ok_or(MediaFailure::Upstream)?;
    if output.get("type").and_then(Value::as_str) == Some("sentence-synthesis") {
        let block =
            output.pointer("/audio/data").and_then(Value::as_str).ok_or(MediaFailure::Upstream)?;
        let remaining = MAX_AUDIO - audio.len();
        if block.len() > remaining.div_ceil(3) * 4 {
            return Err(MediaFailure::TooLarge);
        }
        let bytes = STANDARD.decode(block).map_err(|_| MediaFailure::Upstream)?;
        if bytes.len() > remaining {
            return Err(MediaFailure::TooLarge);
        }
        audio.extend(bytes);
    }
    if output.get("finish_reason").and_then(Value::as_str) == Some("stop") {
        if audio.is_empty() {
            return Err(MediaFailure::Upstream);
        }
        return Ok(true);
    }
    Ok(false)
}

#[cfg(test)]
#[path = "dashscope_speech_tests.rs"]
mod tests;

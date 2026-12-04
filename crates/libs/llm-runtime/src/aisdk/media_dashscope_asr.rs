//! Qwen3-ASR-Flash recording uploads through the DashScope compatible chat API.

use base64::{Engine, engine::general_purpose::STANDARD};
use reqwest::{StatusCode, header, redirect, retry};
use serde_json::{Value, json};

use super::{MediaEndpoint, MediaFailure, MediaFile, MediaOutput};

#[cfg(test)]
#[path = "media_dashscope_asr_tests.rs"]
mod tests;

const MAX_ENCODED_AUDIO: usize = 10_000_000;
const MAX_TRANSCRIPTION_RESPONSE: usize = 256 * 1024;

impl MediaEndpoint {
    pub(super) async fn dashscope_transcribe(
        &self,
        prompt: Option<String>,
        file: Option<MediaFile>,
    ) -> Result<MediaOutput, MediaFailure> {
        let MediaFile { mime, bytes } = file.ok_or(MediaFailure::InvalidInput)?;
        if bytes.is_empty() {
            return Err(MediaFailure::InvalidInput);
        }
        // Only the recording formats accepted by the gateway and Qwen3-ASR-Flash are sent.
        let mime = match mime.as_str() {
            "audio/wav" | "audio/x-wav" | "audio/wave" => "audio/wav",
            "audio/mpeg" | "audio/mp3" => "audio/mpeg",
            "audio/flac" | "audio/ogg" | "audio/webm" => mime.as_str(),
            _ => return Err(MediaFailure::Unsupported),
        };
        let mut audio = format!("data:{mime};base64,");
        if bytes.len() > (MAX_ENCODED_AUDIO - audio.len()) / 4 * 3 {
            return Err(MediaFailure::TooLarge);
        }
        STANDARD.encode_string(bytes, &mut audio);

        let mut messages = Vec::new();
        if let Some(context) =
            prompt.as_deref().map(str::trim).filter(|context| !context.is_empty())
        {
            messages.push(json!({ "role": "system", "content": context }));
        }
        messages.push(json!({
            "role": "user",
            "content": [{ "type": "input_audio", "input_audio": { "data": audio } }]
        }));
        let request = json!({ "model": &self.model, "messages": messages, "stream": false });
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(redirect::Policy::none())
            .retry(retry::never())
            .build()
            .map_err(|_| MediaFailure::Upstream)?;
        let url = format!("{}/{}", self.base.as_str().trim_end_matches('/'), self.path);
        let mut response = client
            .post(url)
            .bearer_auth(&self.bearer)
            .header(header::CONTENT_TYPE, "application/json")
            .body(request.to_string())
            .send()
            .await
            .map_err(|_| MediaFailure::SubmissionUnknown)?;
        match response.status() {
            StatusCode::OK => {}
            StatusCode::PAYLOAD_TOO_LARGE => return Err(MediaFailure::TooLarge),
            _ => return Err(MediaFailure::Upstream),
        }
        if response.content_length().is_some_and(|len| len > MAX_TRANSCRIPTION_RESPONSE as u64) {
            return Err(MediaFailure::TooLarge);
        }
        let mut body = Vec::new();
        while let Some(chunk) =
            response.chunk().await.map_err(|_| MediaFailure::SubmissionUnknown)?
        {
            if chunk.len() > MAX_TRANSCRIPTION_RESPONSE - body.len() {
                return Err(MediaFailure::TooLarge);
            }
            body.extend_from_slice(&chunk);
        }
        let result: Value = serde_json::from_slice(&body).map_err(|_| MediaFailure::Upstream)?;
        match result.pointer("/choices/0/finish_reason").and_then(Value::as_str) {
            Some("stop") => {}
            Some("length") => return Err(MediaFailure::TooLarge),
            _ => return Err(MediaFailure::Upstream),
        }
        let text = result
            .pointer("/choices/0/message/content")
            .and_then(Value::as_str)
            .ok_or(MediaFailure::Upstream)?;
        self.text_output(text.to_owned())
    }
}

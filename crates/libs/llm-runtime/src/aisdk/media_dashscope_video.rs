use std::time::Duration;

use reqwest::{RequestBuilder, StatusCode, Url, header};
use serde::Deserialize;
use serde_json::json;
use tokio_util::sync::CancellationToken;

use super::{
    MAX_TEXT, MAX_VIDEO, MediaEndpoint, MediaFailure, MediaFile, MediaOutput, file_output,
};

#[cfg(test)]
#[path = "media_dashscope_video_tests.rs"]
mod tests;

const POLL_INTERVAL: Duration = Duration::from_secs(15);
const VIDEO_DEADLINE: Duration = Duration::from_secs(15 * 60);
const MAX_TASK_RESPONSE: usize = 256 * 1024;

#[derive(Deserialize)]
struct TaskResponse {
    output: VideoTask,
}

#[derive(Deserialize)]
struct VideoTask {
    task_id: String,
    task_status: TaskStatus,
    video_url: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum TaskStatus {
    Pending,
    Running,
    Succeeded,
    Failed,
    Canceled,
    Unknown,
}

impl MediaEndpoint {
    pub(super) async fn dashscope_video(
        &self,
        prompt: String,
        files: Vec<MediaFile>,
        cancel: &CancellationToken,
        mut progress: impl FnMut(u8) + Send,
    ) -> Result<MediaOutput, MediaFailure> {
        if !files.is_empty() {
            return Err(MediaFailure::Unsupported);
        }
        if prompt.trim().is_empty() || prompt.len() > MAX_TEXT {
            return Err(MediaFailure::InvalidInput);
        }
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|_| MediaFailure::Upstream)?;
        let submit = client
            .post(append_path(&self.base, self.path.split('/'))?)
            .bearer_auth(&self.bearer)
            .header("X-DashScope-Async", "enable")
            .header(header::CONTENT_TYPE, "application/json")
            .body(json!({"model": &self.model, "input": {"prompt": prompt}}).to_string());
        let mut task = tokio::select! {
            biased;
            () = cancel.cancelled() => return Err(MediaFailure::Canceled),
            result = read_task(submit, MediaFailure::SubmissionUnknown) => result?,
        };
        if !valid_task_id(&task.task_id) {
            return Err(MediaFailure::SubmissionUnknown);
        }
        let id = task.task_id.clone();
        let status_url = append_path(&self.base, ["api", "v1", "tasks", id.as_str()])?;
        let work = async {
            loop {
                match task.task_status {
                    TaskStatus::Succeeded => {
                        let url = task
                            .video_url
                            .as_deref()
                            .and_then(|url| Url::parse(url).ok())
                            .ok_or(MediaFailure::Upstream)?;
                        progress(99);
                        let file = self.download(url, "video/", MAX_VIDEO).await?;
                        return Ok(file_output(&file.mime, file.bytes));
                    }
                    TaskStatus::Pending | TaskStatus::Running => {}
                    TaskStatus::Failed | TaskStatus::Canceled | TaskStatus::Unknown => {
                        return Err(MediaFailure::Upstream);
                    }
                }
                tokio::time::sleep(POLL_INTERVAL).await;
                task = read_task(
                    client.get(status_url.clone()).bearer_auth(&self.bearer),
                    MediaFailure::Upstream,
                )
                .await?;
                if task.task_id != id {
                    return Err(MediaFailure::Upstream);
                }
            }
        };
        let failure = tokio::select! {
            biased;
            () = cancel.cancelled() => MediaFailure::Canceled,
            result = tokio::time::timeout(VIDEO_DEADLINE, work) => match result {
                Ok(result) => return result,
                Err(_) => MediaFailure::Upstream,
            },
        };
        // DashScope accepts cancellation while a task is still queued.
        let cancel_url = append_path(&status_url, ["cancel"])?;
        let request = client.post(cancel_url).bearer_auth(&self.bearer).send();
        let _ = tokio::time::timeout(Duration::from_secs(5), request).await;
        Err(failure)
    }
}

fn append_path<'a>(
    base: &Url,
    segments: impl IntoIterator<Item = &'a str>,
) -> Result<Url, MediaFailure> {
    let mut url = base.clone();
    url.path_segments_mut().map_err(|_| MediaFailure::Unsupported)?.pop_if_empty().extend(segments);
    Ok(url)
}

fn valid_task_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

async fn read_task(
    request: RequestBuilder,
    transport_failure: MediaFailure,
) -> Result<VideoTask, MediaFailure> {
    let mut response = request.send().await.map_err(|_| transport_failure)?;
    if response.status() == StatusCode::PAYLOAD_TOO_LARGE {
        return Err(MediaFailure::TooLarge);
    }
    if !response.status().is_success() {
        return Err(MediaFailure::Upstream);
    }
    if response.content_length().is_some_and(|length| length > MAX_TASK_RESPONSE as u64) {
        return Err(MediaFailure::TooLarge);
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| transport_failure)? {
        if chunk.len() > MAX_TASK_RESPONSE - body.len() {
            return Err(MediaFailure::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    let response: TaskResponse = serde_json::from_slice(&body).map_err(|_| transport_failure)?;
    Ok(response.output)
}

pub(super) fn is_video_result_origin(url: &Url) -> bool {
    // Exact service-managed buckets documented for Model Studio video outputs.
    url.scheme() == "https"
        && url.port().is_none()
        && matches!(
            url.host_str(),
            Some(
                "dashscope-result-sh.oss-accelerate.aliyuncs.com"
                    | "dashscope-result-sh.oss-cn-shanghai.aliyuncs.com"
                    | "dashscope-result-bj.oss-accelerate.aliyuncs.com"
                    | "dashscope-result-bj.oss-cn-beijing.aliyuncs.com"
                    | "dashscope-a717.oss-accelerate.aliyuncs.com"
                    | "dashscope-result.oss-cn-beijing.aliyuncs.com"
            )
        )
}

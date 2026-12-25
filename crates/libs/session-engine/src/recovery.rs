use session_port::{ModelRecovery, RecoveryPhase};
use crate::processor_events::StreamEvent;
use message_types::AssistantError;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

pub fn retry_allowed(error: &str, is_acp: bool) -> bool {
    if error == "模型响应超时" {
        return true;
    }
    match serde_json::from_str::<AssistantError>(error) {
        Ok(AssistantError::APIError { metadata: Some(metadata), .. })
            if metadata.get("replay_safe").is_some_and(|value| value == "false") =>
        {
            false
        }
        Ok(AssistantError::APIError { is_retryable, .. }) if !is_acp => is_retryable,
        Ok(AssistantError::Unknown { message }) if is_acp => {
            is_acp_retryable_error(&message)
        }
        Ok(AssistantError::APIError { message, .. }) if is_acp => {
            is_acp_retryable_error(&message)
        }
        _ => false,
    }
}

pub struct RetryBudget {
    failures: u64,
    current_attempt: u64,
    max_attempts: u64,
    backoff_ms: u64,
}

impl Default for RetryBudget {
    fn default() -> Self {
        Self::new(5, 500)
    }
}

impl RetryBudget {
    pub fn new(additional_retries: u32, backoff_ms: u64) -> Self {
        Self {
            failures: 0,
            current_attempt: 0,
            max_attempts: u64::from(additional_retries) + 1,
            backoff_ms,
        }
    }

    fn emit(
        &self,
        sink: &mut dyn FnMut(StreamEvent) -> bool,
        phase: RecoveryPhase,
        wait_ms: u64,
        reason: &str,
        next_action: &str,
    ) -> bool {
        sink(StreamEvent::ModelRecovery(ModelRecovery {
            attempt: self.current_attempt,
            max_attempts: self.max_attempts,
            wait_ms,
            reason: reason.into(),
            phase,
            next_action: next_action.into(),
        }))
    }

    pub fn run<T>(
        &mut self,
        is_acp: bool,
        cancellation: Option<&CancellationToken>,
        sink: &mut dyn FnMut(StreamEvent) -> bool,
        mut operation: impl FnMut(&mut dyn FnMut(StreamEvent) -> bool) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut recovering = false;
        let mut connection_failures = 0u64;
        loop {
            if cancellation.is_some_and(CancellationToken::is_cancelled) {
                self.emit(sink, RecoveryPhase::Cancelled, 0, "执行已取消", "需要时重新发送请求");
                return Err("执行已取消".into());
            }
            self.current_attempt = self.failures + 1;
            let mut output_started = false;
            let mut consumer_closed = false;
            let result = operation(&mut |event| {
                output_started |= matches!(&event, StreamEvent::Delta(text) if !text.is_empty())
                    || matches!(&event, StreamEvent::Tool(_))
                    || matches!(&event, StreamEvent::ModelToolCalls(calls) if !calls.is_empty());
                let accepted = sink(event);
                consumer_closed |= !accepted;
                accepted
            });
            if consumer_closed {
                return Err("stream consumer stopped".into());
            }
            if cancellation.is_some_and(CancellationToken::is_cancelled) {
                self.emit(sink, RecoveryPhase::Cancelled, 0, "执行已取消", "需要时重新发送请求");
                return Err("执行已取消".into());
            }
            match result {
                Ok(value) => {
                    if recovering
                        && !self.emit(
                            sink,
                            RecoveryPhase::Recovered,
                            0,
                            "模型请求已恢复",
                            "继续当前请求",
                        )
                    {
                        return Err("stream consumer stopped".into());
                    }
                    return Ok(value);
                }
                Err(error) => {
                    if error == "stream consumer stopped" {
                        return Err(error);
                    }
                    let transient = retry_allowed(&error, is_acp);
                    let parsed = serde_json::from_str::<AssistantError>(&error).ok();
                    let connection_failure = !is_acp
                        && transient
                        && matches!(
                            &parsed,
                            Some(AssistantError::APIError { metadata: Some(metadata), .. })
                                if metadata.get("connection_failure").is_some_and(|value| value == "true")
                        );
                    let exhausted = !connection_failure && self.failures + 1 >= self.max_attempts;
                    let message = serde_json::from_str::<AssistantError>(&error)
                        .ok()
                        .and_then(|err| serde_json::to_value(err).ok())
                        .and_then(|value| {
                            value
                                .get("message")
                                .and_then(serde_json::Value::as_str)
                                .map(str::to_owned)
                        })
                        .unwrap_or_else(|| error.clone());
                    let reason = agent_util::truncate_with_ellipsis(
                        &agent_util::credentials::scrub_credentials(&message),
                        240,
                    );
                    if output_started || !transient || exhausted {
                        let action = if output_started {
                            "已保留部分输出；请检查结果后重新发送，避免重复工具操作"
                        } else if exhausted {
                            "重试预算已耗尽；请检查网络与模型服务后重新发送"
                        } else {
                            "请检查模型是否启用、配置及鉴权后重新发送"
                        };
                        if !self.emit(sink, RecoveryPhase::Stopped, 0, &reason, action) {
                            return Err("stream consumer stopped".into());
                        }
                        if output_started
                            && (transient
                                || error == "模型未返回内容"
                                || crate::request_overflow::is_prompt_too_long_error(&error)
                                || crate::request_overflow::input_length_range_max(&error).is_some())
                        {
                            let mut error = serde_json::from_str::<AssistantError>(&error)
                                .unwrap_or(AssistantError::Unknown { message: error });
                            crate::replay_safety::prevent_error_replay(&mut error);
                            return Err(
                                serde_json::to_string(&error).expect("assistant error serializes")
                            );
                        }
                        return Err(error);
                    }
                    let wait_ms = if connection_failure {
                        let delay = 5_000u64
                            .saturating_mul(
                                1u64.checked_shl(connection_failures.min(32) as u32)
                                    .unwrap_or(u64::MAX),
                            )
                            .min(60_000);
                        connection_failures = connection_failures.saturating_add(1);
                        delay
                    } else {
                        connection_failures = 0;
                        let local = provider_retry_backoff_ms(
                            self.backoff_ms,
                            self.failures.min(u64::from(u32::MAX)) as u32,
                        );
                        parsed
                            .as_ref()
                            .and_then(crate::retry_delay::retry_after_ms)
                            .unwrap_or(local)
                            .min(crate::retry_delay::RETRY_MAX_DELAY)
                    };
                    let accepted = if connection_failure {
                        sink(StreamEvent::ModelRecovery(ModelRecovery {
                            attempt: connection_failures,
                            max_attempts: 0,
                            wait_ms,
                            reason: "模型服务连接中断".into(),
                            phase: RecoveryPhase::Waiting,
                            next_action: "等待网络恢复后重连；可随时取消".into(),
                        }))
                    } else {
                        self.emit(sink, RecoveryPhase::Waiting, wait_ms, &reason, "等待后重试同一模型")
                    };
                    if !accepted {
                        return Err("stream consumer stopped".into());
                    }
                    if !connection_failure {
                        self.failures = self.failures.saturating_add(1);
                    }
                    recovering = true;
                    let deadline = Instant::now() + Duration::from_millis(wait_ms);
                    while Instant::now() < deadline {
                        if cancellation.is_some_and(CancellationToken::is_cancelled) {
                            break;
                        }
                        std::thread::sleep(
                            deadline
                                .saturating_duration_since(Instant::now())
                                .min(Duration::from_millis(50)),
                        );
                    }
                }
            }
        }
    }
}


pub fn is_acp_retryable_error(error: &str) -> bool {
    let normalized = error.to_ascii_lowercase();
    normalized.contains("模型响应超时")
        || normalized.contains("timed out")
        || normalized.contains("timeout")
        || normalized.contains("acp session changed:")
        || normalized.contains("acp agent disconnected during request")
        || normalized.contains("queue owner disconnected before prompt completion")
        || normalized.contains("error decoding response body")
        || normalized.contains("eof while parsing a value")
}

const MAX_PROVIDER_RETRY_BACKOFF_MS: u64 = 5_000;

pub fn provider_retry_backoff_ms(initial_backoff_ms: u64, retry_index: u32) -> u64 {
    let multiplier = 1u64.checked_shl(retry_index).unwrap_or(u64::MAX);
    initial_backoff_ms.saturating_mul(multiplier).min(MAX_PROVIDER_RETRY_BACKOFF_MS)
}

#[cfg(test)]
#[path = "recovery_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "recovery_classification_tests.rs"]
mod classification_tests;

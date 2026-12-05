//! 将运行时事件和指标输出为 INFO 级别的 `tracing` 结构化日志。
//!
//! # 示例
//!
//! ```ignore
//! use observer_backends::LogObserver;
//! use observer_types::Observer;
//!
//! let observer = LogObserver::new();
//! observer.name(); // 返回 "log"
//! ```

use observer_types::{Observer, ObserverEvent, ObserverMetric};
use std::any::Any;
use tracing::info;

/// 无状态的结构化日志观察者，可接入现有 `tracing` 日志设施。
pub struct LogObserver;

impl Default for LogObserver {
    fn default() -> Self {
        Self::new()
    }
}

impl LogObserver {
    /// 创建无状态日志观察者。
    ///
    /// # 示例
    ///
    /// ```ignore
    /// use observer_backends::LogObserver;
    ///
    /// let observer = LogObserver::new();
    /// ```
    pub fn new() -> Self {
        Self
    }
}

impl Observer for LogObserver {
    /// 根据事件类型输出对应的结构化字段。
    ///
    /// # 事件类型与输出格式
    ///
    /// | 事件类型 | 日志消息 | 关键字段 |
    /// |---------|---------|---------|
    /// | `AgentStart` | `agent.start` | `provider`, `model` |
    /// | `AgentEnd` | `agent.end` | `provider`, `model`, `duration_ms`, `tokens`, `cost_usd` |
    /// | `ToolCallStart` | `tool.start` | `tool` |
    /// | `ToolCall` | `tool.call` | `tool`, `duration_ms`, `success` |
    /// | `TurnComplete` | `turn.complete` | (无) |
    /// | `ChannelMessage` | `channel.message` | `channel`, `direction` |
    /// | `Error` | `error` | `component`, `error` |
    /// | `LlmRequest` | `llm.request` | `provider`, `model`, `messages_count` |
    /// | `LlmResponse` | `llm.response` | `provider`, `model`, `duration_ms`, `success`, `error`, `input_tokens`, `output_tokens` |
    fn record_event(&self, event: &ObserverEvent) {
        match event {
            ObserverEvent::AgentStart { provider, model } => {
                info!(provider = %provider, model = %model, "agent.start");
            }
            ObserverEvent::AgentEnd { provider, model, duration, tokens_used, cost_usd } => {
                // 将 Duration 转换为毫秒，溢出时使用 u64::MAX 作为安全回退
                let ms = u64::try_from(duration.as_millis()).unwrap_or(u64::MAX);
                info!(provider = %provider, model = %model, duration_ms = ms, tokens = ?tokens_used, cost_usd = ?cost_usd, "agent.end");
            }
            ObserverEvent::ToolCallStart { tool } => {
                info!(tool = %tool, "tool.start");
            }
            ObserverEvent::ToolCall { tool, duration, success } => {
                let ms = u64::try_from(duration.as_millis()).unwrap_or(u64::MAX);
                info!(tool = %tool, duration_ms = ms, success = success, "tool.call");
            }
            ObserverEvent::TurnComplete => {
                info!("turn.complete");
            }
            ObserverEvent::ChannelMessage { channel, direction } => {
                info!(channel = %channel, direction = %direction, "channel.message");
            }
            ObserverEvent::Error { component, message } => {
                info!(component = %component, error = %message, "error");
            }
            ObserverEvent::LlmRequest { provider, model, messages_count } => {
                info!(
                    provider = %provider,
                    model = %model,
                    messages_count = messages_count,
                    "llm.request"
                );
            }
            ObserverEvent::LlmResponse {
                provider,
                model,
                duration,
                success,
                error_message,
                input_tokens,
                output_tokens,
                cached_tokens,
                reasoning_tokens,
            } => {
                let ms = u64::try_from(duration.as_millis()).unwrap_or(u64::MAX);
                info!(
                    provider = %provider,
                    model = %model,
                    duration_ms = ms,
                    success = success,
                    error = ?error_message,
                    input_tokens = ?input_tokens,
                    output_tokens = ?output_tokens,
                    cached_tokens = ?cached_tokens,
                    reasoning_tokens = ?reasoning_tokens,
                    "llm.response"
                );
            }
        }
    }

    /// 将性能指标输出为结构化日志。
    ///
    /// # 指标类型与输出格式
    ///
    /// | 指标类型 | 日志消息 | 字段名 |
    /// |---------|---------|--------|
    /// | `RequestLatency` | `metric.request_latency` | `latency_ms` |
    /// | `TokensUsed` | `metric.tokens_used` | `tokens` |
    /// | `ActiveSessions` | `metric.active_sessions` | `sessions` |
    /// | `QueueDepth` | `metric.queue_depth` | `depth` |
    fn record_metric(&self, metric: &ObserverMetric) {
        match metric {
            ObserverMetric::RequestLatency(d) => {
                let ms = u64::try_from(d.as_millis()).unwrap_or(u64::MAX);
                info!(latency_ms = ms, "metric.request_latency");
            }
            ObserverMetric::TokensUsed(t) => {
                info!(tokens = t, "metric.tokens_used");
            }
            ObserverMetric::ActiveSessions(s) => {
                info!(sessions = s, "metric.active_sessions");
            }
            ObserverMetric::QueueDepth(d) => {
                info!(depth = d, "metric.queue_depth");
            }
        }
    }

    fn name(&self) -> &str {
        "log"
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(test)]
mod tests;

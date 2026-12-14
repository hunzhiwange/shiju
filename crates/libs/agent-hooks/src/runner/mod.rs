use std::time::Duration;

use futures_util::{FutureExt, future::join_all};
use serde_json::Value;
use std::panic::AssertUnwindSafe;
use tracing::info;

use channel_types::ChannelMessage;
use model_types::{ChatMessage, ChatResponse};
use tool_types::ToolResult;

use super::traits::{HookHandler, HookResult};

pub struct HookRunner {
    handlers: Vec<Box<dyn HookHandler>>,
    cleanup: Option<std::sync::Arc<dyn crate::HookCleanup>>,
}

tokio::task_local! { static PERMISSION_HOOK_ACTIVE: (); }

impl HookRunner {
    pub async fn run_permission_request(
        &self,
        name: &str,
        input: &Value,
    ) -> anyhow::Result<Option<bool>> {
        anyhow::ensure!(
            PERMISSION_HOOK_ACTIVE.try_with(|_| ()).is_err(),
            "recursive permission hook request"
        );
        PERMISSION_HOOK_ACTIVE
            .scope((), async {
                let mut verdict = None;
                for handler in &self.handlers {
                    let result = AssertUnwindSafe(handler.permission_request(name, input))
                        .catch_unwind()
                        .await
                        .map_err(|_| anyhow::anyhow!("permission hook panicked"))??;
                    if result == Some(false) {
                        return Ok(Some(false));
                    }
                    if result.is_some() {
                        verdict = result;
                    }
                }
                Ok(verdict)
            })
            .await
    }

    pub fn new() -> Self {
        Self { handlers: Vec::new(), cleanup: None }
    }

    pub fn set_cleanup(&mut self, cleanup: std::sync::Arc<dyn crate::HookCleanup>) {
        self.cleanup = Some(cleanup);
    }

    pub fn register(&mut self, handler: Box<dyn HookHandler>) {
        self.handlers.push(handler);
        self.handlers.sort_by_key(|h| std::cmp::Reverse(h.priority()));
    }

    pub async fn fire_gateway_start(&self, host: &str, port: u16) {
        let futs: Vec<_> = self.handlers.iter().map(|h| h.on_gateway_start(host, port)).collect();
        join_all(futs).await;
    }

    pub async fn fire_gateway_stop(&self) {
        if let Some(cleanup) = &self.cleanup { cleanup.gateway_stop().await; }
        let futs: Vec<_> = self.handlers.iter().map(|h| h.on_gateway_stop()).collect();
        join_all(futs).await;
    }

    pub async fn compact(&self, input: &serde_json::Value) -> anyhow::Result<()> {
        for handler in &self.handlers {
            handler.compact(input).await?;
        }
        Ok(())
    }

    pub async fn model_request(&self, input: &serde_json::Value) {
        for handler in &self.handlers {
            handler.model_request(input).await;
        }
    }

    pub async fn user_prompt_submit(&self, input: &serde_json::Value) -> anyhow::Result<()> {
        for handler in &self.handlers {
            handler.user_prompt_submit(input).await?;
        }
        Ok(())
    }

    pub async fn turn_end(
        &self,
        input: &serde_json::Value,
    ) -> anyhow::Result<crate::TurnEndOutcome> {
        let mut outcome = crate::TurnEndOutcome::default();
        for handler in &self.handlers {
            outcome.merge(handler.turn_end(input).await?);
        }
        Ok(outcome)
    }

    pub async fn subagent(&self, input: &serde_json::Value) -> anyhow::Result<Vec<String>> {
        let mut contexts = Vec::new();
        for handler in &self.handlers {
            contexts.extend(handler.subagent(input).await?);
        }
        Ok(contexts)
    }

    pub async fn start_session(&self, input: &serde_json::Value) -> anyhow::Result<()> {
        for handler in &self.handlers {
            handler.start_session(input).await?;
        }
        Ok(())
    }

    pub async fn fire_session_start(&self, session_id: &str, channel: &str) {
        let futs: Vec<_> =
            self.handlers.iter().map(|h| h.on_session_start(session_id, channel)).collect();
        join_all(futs).await;
    }

    pub async fn fire_session_end(&self, session_id: &str, channel: &str) {
        if let Some(cleanup) = &self.cleanup { cleanup.session_end(session_id).await; }
        let futs: Vec<_> =
            self.handlers.iter().map(|h| h.on_session_end(session_id, channel)).collect();
        join_all(futs).await;
    }

    pub async fn fire_llm_input(&self, messages: &[ChatMessage], model: &str) {
        let futs: Vec<_> = self.handlers.iter().map(|h| h.on_llm_input(messages, model)).collect();
        join_all(futs).await;
    }

    pub async fn fire_llm_output(&self, response: &ChatResponse) {
        let futs: Vec<_> = self.handlers.iter().map(|h| h.on_llm_output(response)).collect();
        join_all(futs).await;
    }

    pub async fn fire_after_tool_call(&self, tool: &str, result: &ToolResult, duration: Duration) {
        let futs: Vec<_> =
            self.handlers.iter().map(|h| h.on_after_tool_call(tool, result, duration)).collect();
        join_all(futs).await;
    }

    pub async fn fire_message_sent(&self, channel: &str, recipient: &str, content: &str) {
        let futs: Vec<_> =
            self.handlers.iter().map(|h| h.on_message_sent(channel, recipient, content)).collect();
        join_all(futs).await;
    }

    pub async fn run_before_model_resolve(
        &self,
        mut provider: String,
        mut model: String,
    ) -> HookResult<(String, String)> {
        for h in &self.handlers {
            let hook_name = h.name();
            match AssertUnwindSafe(h.before_model_resolve(provider.clone(), model.clone()))
                .catch_unwind()
                .await
            {
                Ok(HookResult::Continue((p, m))) => {
                    provider = p;
                    model = m;
                }
                Ok(HookResult::Cancel(reason)) => {
                    info!(hook = hook_name, reason, "before_model_resolve cancelled by hook");
                    return HookResult::Cancel(reason);
                }
                Err(_) => {
                    tracing::error!(
                        hook = hook_name,
                        "before_model_resolve hook panicked; continuing with previous values"
                    );
                }
            }
        }
        HookResult::Continue((provider, model))
    }

    pub async fn run_before_prompt_build(&self, mut prompt: String) -> HookResult<String> {
        for h in &self.handlers {
            let hook_name = h.name();
            match AssertUnwindSafe(h.before_prompt_build(prompt.clone())).catch_unwind().await {
                Ok(HookResult::Continue(p)) => prompt = p,
                Ok(HookResult::Cancel(reason)) => {
                    info!(hook = hook_name, reason, "before_prompt_build cancelled by hook");
                    return HookResult::Cancel(reason);
                }
                Err(_) => {
                    tracing::error!(
                        hook = hook_name,
                        "before_prompt_build hook panicked; continuing with previous value"
                    );
                }
            }
        }
        HookResult::Continue(prompt)
    }

    pub async fn run_before_llm_call(
        &self,
        mut messages: Vec<ChatMessage>,
        mut model: String,
    ) -> HookResult<(Vec<ChatMessage>, String)> {
        for h in &self.handlers {
            let hook_name = h.name();
            match AssertUnwindSafe(h.before_llm_call(messages.clone(), model.clone()))
                .catch_unwind()
                .await
            {
                Ok(HookResult::Continue((m, mdl))) => {
                    messages = m;
                    model = mdl;
                }
                Ok(HookResult::Cancel(reason)) => {
                    info!(hook = hook_name, reason, "before_llm_call cancelled by hook");
                    return HookResult::Cancel(reason);
                }
                Err(_) => {
                    tracing::error!(
                        hook = hook_name,
                        "before_llm_call hook panicked; rejecting execution"
                    );
                    return HookResult::Cancel("before_llm_call hook panicked".into());
                }
            }
        }
        HookResult::Continue((messages, model))
    }

    pub async fn run_before_tool_call(
        &self,
        mut name: String,
        mut args: Value,
    ) -> HookResult<(String, Value)> {
        for h in &self.handlers {
            let hook_name = h.name();
            match AssertUnwindSafe(h.before_tool_call(name.clone(), args.clone()))
                .catch_unwind()
                .await
            {
                Ok(HookResult::Continue((n, a))) => {
                    name = n;
                    args = a;
                }
                Ok(HookResult::Cancel(reason)) => {
                    info!(hook = hook_name, reason, "before_tool_call cancelled by hook");
                    return HookResult::Cancel(reason);
                }
                Err(_) => {
                    tracing::error!(
                        hook = hook_name,
                        "before_tool_call hook panicked; rejecting execution"
                    );
                    return HookResult::Cancel("before_tool_call hook panicked".into());
                }
            }
        }
        HookResult::Continue((name, args))
    }

    pub async fn run_on_message_received(
        &self,
        mut message: ChannelMessage,
    ) -> HookResult<ChannelMessage> {
        for h in &self.handlers {
            let hook_name = h.name();
            match AssertUnwindSafe(h.on_message_received(message.clone())).catch_unwind().await {
                Ok(HookResult::Continue(m)) => message = m,
                Ok(HookResult::Cancel(reason)) => {
                    info!(hook = hook_name, reason, "on_message_received cancelled by hook");
                    return HookResult::Cancel(reason);
                }
                Err(_) => {
                    tracing::error!(
                        hook = hook_name,
                        "on_message_received hook panicked; continuing with previous message"
                    );
                }
            }
        }
        HookResult::Continue(message)
    }

    pub async fn run_on_message_sending(
        &self,
        mut channel: String,
        mut recipient: String,
        mut content: String,
    ) -> HookResult<(String, String, String)> {
        for h in &self.handlers {
            let hook_name = h.name();
            match AssertUnwindSafe(h.on_message_sending(
                channel.clone(),
                recipient.clone(),
                content.clone(),
            ))
            .catch_unwind()
            .await
            {
                Ok(HookResult::Continue((c, r, ct))) => {
                    channel = c;
                    recipient = r;
                    content = ct;
                }
                Ok(HookResult::Cancel(reason)) => {
                    info!(hook = hook_name, reason, "on_message_sending cancelled by hook");
                    return HookResult::Cancel(reason);
                }
                Err(_) => {
                    tracing::error!(
                        hook = hook_name,
                        "on_message_sending hook panicked; continuing with previous message"
                    );
                }
            }
        }
        HookResult::Continue((channel, recipient, content))
    }
}

impl Default for HookRunner {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
mod permission_tests;

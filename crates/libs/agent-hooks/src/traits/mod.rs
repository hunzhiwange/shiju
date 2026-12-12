use async_trait::async_trait;
use serde_json::Value;
use std::time::Duration;

use channel_types::ChannelMessage;
use model_types::{ChatMessage, ChatResponse};
use tool_types::ToolResult;

#[derive(Debug, Clone)]
pub enum HookResult<T> {
    Continue(T),
    Cancel(String),
}

impl<T> HookResult<T> {
    pub fn is_cancel(&self) -> bool {
        matches!(self, HookResult::Cancel(_))
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub trait HookHandlerBounds: Send + Sync {}

#[cfg(not(target_arch = "wasm32"))]
impl<T: Send + Sync> HookHandlerBounds for T {}

#[cfg(target_arch = "wasm32")]
pub trait HookHandlerBounds {}

#[cfg(target_arch = "wasm32")]
impl<T> HookHandlerBounds for T {}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
pub trait HookHandler: HookHandlerBounds {
    async fn permission_request(
        &self,
        _name: &str,
        _input: &Value,
    ) -> anyhow::Result<Option<bool>> {
        Ok(None)
    }

    fn name(&self) -> &str;

    fn priority(&self) -> i32 {
        0
    }

    async fn on_gateway_start(&self, _host: &str, _port: u16) {}

    async fn on_gateway_stop(&self) {}

    async fn on_session_start(&self, _session_id: &str, _channel: &str) {}

    async fn compact(&self, _input: &serde_json::Value) -> anyhow::Result<()> {
        Ok(())
    }

    async fn turn_end(
        &self,
        _input: &serde_json::Value,
    ) -> anyhow::Result<crate::TurnEndOutcome> {
        Ok(Default::default())
    }

    async fn subagent(&self, _input: &serde_json::Value) -> anyhow::Result<Vec<String>> {
        Ok(Vec::new())
    }

    async fn model_request(&self, _input: &serde_json::Value) {}

    async fn user_prompt_submit(&self, _input: &serde_json::Value) -> anyhow::Result<()> {
        Ok(())
    }

    async fn start_session(&self, input: &serde_json::Value) -> anyhow::Result<()> {
        self.on_session_start(input["session_id"].as_str().unwrap_or_default(), "").await;
        Ok(())
    }

    async fn on_session_end(&self, _session_id: &str, _channel: &str) {}

    async fn on_llm_input(&self, _messages: &[ChatMessage], _model: &str) {}

    async fn on_llm_output(&self, _response: &ChatResponse) {}

    async fn on_after_tool_call(&self, _tool: &str, _result: &ToolResult, _duration: Duration) {}

    async fn on_message_sent(&self, _channel: &str, _recipient: &str, _content: &str) {}

    async fn before_model_resolve(
        &self,
        provider: String,
        model: String,
    ) -> HookResult<(String, String)> {
        HookResult::Continue((provider, model))
    }

    async fn before_prompt_build(&self, prompt: String) -> HookResult<String> {
        HookResult::Continue(prompt)
    }

    async fn before_llm_call(
        &self,
        messages: Vec<ChatMessage>,
        model: String,
    ) -> HookResult<(Vec<ChatMessage>, String)> {
        HookResult::Continue((messages, model))
    }

    async fn before_tool_call(&self, name: String, args: Value) -> HookResult<(String, Value)> {
        HookResult::Continue((name, args))
    }

    async fn on_message_received(&self, message: ChannelMessage) -> HookResult<ChannelMessage> {
        HookResult::Continue(message)
    }

    async fn on_message_sending(
        &self,
        channel: String,
        recipient: String,
        content: String,
    ) -> HookResult<(String, String, String)> {
        HookResult::Continue((channel, recipient, content))
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
#[path = "mod_tests.rs"]
mod mod_tests;

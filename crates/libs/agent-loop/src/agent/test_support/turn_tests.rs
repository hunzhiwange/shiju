use crate::agent::Agent;
use agent_observability::{NoopObserver, Observer};
use model_types::ProviderCapabilities;
use model_types::{ChatMessage, ChatRequest, ChatResponse, Provider, ToolCall};
use tool_types::{Tool, ToolResult};
use anyhow::{Result, anyhow};
use async_trait::async_trait;
use parking_lot::Mutex;
use std::path::PathBuf;
use std::sync::Arc;
use config_agent::AgentDefinitionConfig;

#[derive(Default)]
struct ProviderState {
    responses: Vec<Result<ChatResponse, String>>,
    seen_messages: Vec<Vec<ChatMessage>>,
}

#[derive(Clone, Default)]
pub struct ProviderHandle {
    state: Arc<Mutex<ProviderState>>,
}

impl ProviderHandle {
    pub fn with_responses(responses: Vec<Result<ChatResponse, String>>) -> Self {
        Self {
            state: Arc::new(Mutex::new(ProviderState {
                responses,
                seen_messages: Vec::new(),
            })),
        }
    }

    fn provider(&self) -> Box<dyn Provider> {
        Box::new(RecordingProvider { state: self.state.clone(), native_tools: false })
    }

    pub fn native_provider(&self) -> Box<dyn Provider> {
        Box::new(RecordingProvider { state: self.state.clone(), native_tools: true })
    }

    pub fn seen_messages(&self) -> Vec<Vec<ChatMessage>> {
        self.state.lock().seen_messages.clone()
    }
}

struct RecordingProvider {
    state: Arc<Mutex<ProviderState>>,
    native_tools: bool,
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Provider for RecordingProvider {
    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            native_tool_search: false,
            native_tool_calling: self.native_tools,
            vision: false,
        }
    }

    async fn chat_with_system(
        &self,
        _system_prompt: Option<&str>,
        _message: &str,
        _model: &str,
        _temperature: f64,
    ) -> Result<String> {
        Ok("unused".to_string())
    }

    async fn chat(
        &self,
        request: ChatRequest<'_>,
        _model: &str,
        _temperature: f64,
    ) -> Result<ChatResponse> {
        let mut state = self.state.lock();
        state.seen_messages.push(request.messages.to_vec());

        if state.responses.is_empty() {
            return Ok(text_response("done"));
        }

        match state.responses.remove(0) {
            Ok(response) => Ok(response),
            Err(message) => Err(anyhow!(message)),
        }
    }
}

struct EchoTool;

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Tool for EchoTool {
    fn name(&self) -> &str {
        "echo"
    }

    fn description(&self) -> &str {
        "echo"
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({"type": "object"})
    }

    async fn execute(&self, _args: serde_json::Value) -> Result<ToolResult> {
        Ok(ToolResult { success: true, output: "tool-out".to_string(), error: None })
    }
}

pub fn text_response(text: &str) -> ChatResponse {
    ChatResponse {
        text: Some(text.to_string()),
        tool_calls: Vec::new(),
        usage: None,
        reasoning_content: None,
    }
}

fn tool_response() -> ChatResponse {
    ChatResponse {
        text: Some(String::new()),
        tool_calls: vec![ToolCall {
            kind: Default::default(),
            namespace: None,
            id: "tc1".to_string(),
            name: "echo".to_string(),
            arguments: "{}".to_string(),
        }],
        usage: None,
        reasoning_content: None,
    }
}

fn build_agent<H: crate::agent::AgentHost>(
    provider: Box<dyn Provider>,
    config: AgentDefinitionConfig,
) -> Agent<H> {
    let observer: Arc<dyn Observer> = Arc::new(NoopObserver);

    Agent::<H>::builder()
        .provider(provider)
        .tools(vec![Box::new(EchoTool)])
        .observer(observer)
        .config(config)
        .model_name("base-model".to_string())
        .workspace_dir(PathBuf::from("/tmp"))
        .build()
        .expect("agent should build with required dependencies")
}

fn default_agent<H: crate::agent::AgentHost>(provider: Box<dyn Provider>) -> Agent<H> {
    build_agent::<H>(
        provider,
        AgentDefinitionConfig::default(),
    )
}

fn final_user_message(messages: &[ChatMessage]) -> &ChatMessage {
    messages
        .iter()
        .rfind(|message| message.role == "user")
        .expect("request should contain user message")
}

pub async fn collect_chunks(mut rx: tokio::sync::mpsc::Receiver<String>) -> Vec<String> {
    let mut chunks = Vec::new();
    while let Some(chunk) = rx.recv().await {
        chunks.push(chunk);
    }
    chunks
}

pub fn run_single_method_is_available_on_agent_type<H: crate::agent::AgentHost>() {
    let method = Agent::<H>::run_single;

    let _ = method;
}

pub async fn turn_uses_ephemeral_system_reminder_and_enriches_user_message<H: crate::agent::AgentHost>() {
    let provider = ProviderHandle::with_responses(vec![Ok(text_response("hello"))]);
    let mut agent = default_agent::<H>(
        provider.provider(),
    );

    let response = agent.turn("hi").await.expect("turn should succeed");

    assert_eq!(response, "hello");
    assert_eq!(agent.history()[0].role, "user");
    assert_eq!(agent.history()[1].content, "hello");

    let requests = provider.seen_messages();
    let user = final_user_message(&requests[0]);
    assert!(user.content.contains("] hi"));
}

pub async fn agent_and_query_engine_use_ephemeral_agent_context_each_turn<H: crate::agent::AgentHost>() {
    let provider = ProviderHandle::with_responses(vec![
        Ok(text_response("first")),
        Ok(text_response("second")),
    ]);
    let mut agent = default_agent::<H>(
        provider.provider(),
    );

    agent.turn("one").await.expect("first turn should succeed");
    agent.turn("two").await.expect("second turn should succeed");

    let requests = provider.seen_messages();
    assert_eq!(requests.len(), 2);
    for request in &requests {
        assert_eq!(request[0].role, "user");
        assert!(request[0].content.starts_with("<system-reminder>"));
    }
    assert!(agent.history().iter().all(|message| !message.content.contains("<system-reminder>")));
    assert!(agent.history().iter().all(|message| message.role != "system"));
}

pub async fn agent_and_query_engine_use_ephemeral_stream_context_each_turn<H: crate::agent::AgentHost>() {
    let provider = ProviderHandle::with_responses(vec![
        Ok(text_response("first")),
        Ok(text_response("second")),
    ]);
    let mut agent = default_agent::<H>(
        provider.provider(),
    );
    let (on_delta, _receiver) = tokio::sync::mpsc::channel(128);

    agent
        .turn_with_stream("one", on_delta.clone())
        .await
        .expect("first stream turn should succeed");
    agent.turn_with_stream("two", on_delta).await.expect("second stream turn should succeed");

    let requests = provider.seen_messages();
    assert_eq!(requests.len(), 2);
    assert!(requests.iter().all(|request| request[0].content.starts_with("<system-reminder>")));
    assert!(agent.history().iter().all(|message| !message.content.contains("<system-reminder>")));
}

pub async fn turn_timestamp_uses_configured_timezone<H: crate::agent::AgentHost>() {
    let provider = ProviderHandle::with_responses(vec![Ok(text_response("hello"))]);
    let mut agent = default_agent::<H>(
        provider.provider(),
    );
    agent.fixture_timezone(runtime_time::zones::UTC);

    agent.turn("hi").await.expect("turn should succeed");

    let requests = provider.seen_messages();
    let user = final_user_message(&requests[0]);
    assert!(user.content.contains("+00:00 (UTC)"));
    assert!(user.content.ends_with("] hi"));
}

pub async fn turn_executes_tool_calls_and_returns_final_response<H: crate::agent::AgentHost>() {
    let provider =
        ProviderHandle::with_responses(vec![Ok(tool_response()), Ok(text_response("done"))]);
    let mut agent = default_agent::<H>(
        provider.provider(),
    );

    let response = agent.turn("use a tool").await.expect("tool loop should finish");

    assert_eq!(response, "done");
    assert!(agent.history().iter().any(|message| message.role == "tool"));
    assert_eq!(provider.seen_messages().len(), 2);
}

pub async fn turn_propagates_provider_error<H: crate::agent::AgentHost>() {
    let provider = ProviderHandle::with_responses(vec![Err("provider failed".to_string())]);
    let mut agent = default_agent::<H>(
        provider.provider(),
    );

    let error = agent.turn("hi").await.expect_err("provider error should propagate");

    assert!(error.to_string().contains("provider failed"));
}

pub async fn turn_trims_history_after_success<H: crate::agent::AgentHost>() {
    let provider = ProviderHandle::with_responses(vec![Ok(text_response("trimmed"))]);
    let config = AgentDefinitionConfig {
        max_history_messages: 1,
        ..Default::default()
    };
    let mut agent = build_agent::<H>(
        provider.provider(),
        config,
    );

    let response = agent.turn("short history").await.expect("turn should succeed");

    assert_eq!(response, "trimmed");
    assert_eq!(agent.history().iter().filter(|message| message.role == "system").count(), 0);
    assert_eq!(agent.history().iter().filter(|message| message.role != "system").count(), 1);
    assert_eq!(
        agent.history().last().expect("assistant response should remain").content,
        "trimmed"
    );
}

pub async fn turn_with_stream_sends_progress_and_final_response<H: crate::agent::AgentHost>() {
    let provider = ProviderHandle::with_responses(vec![Ok(text_response("streamed answer"))]);
    let mut agent = default_agent::<H>(
        provider.provider(),
    );
    let (tx, rx) = tokio::sync::mpsc::channel(8);

    let response = agent.turn_with_stream("hi", tx).await.expect("streaming turn should succeed");

    let chunks = collect_chunks(rx).await;

    assert_eq!(response, "streamed answer");
    assert!(chunks.iter().any(|chunk| chunk.contains("思考中")));
    assert!(chunks.iter().any(|chunk| chunk == "streamed "));
    assert!(chunks.iter().any(|chunk| chunk == "answer"));
}

pub async fn turn_with_stream_timestamp_uses_configured_timezone<H: crate::agent::AgentHost>() {
    let provider = ProviderHandle::with_responses(vec![Ok(text_response("streamed answer"))]);
    let mut agent = default_agent::<H>(
        provider.provider(),
    );
    agent.fixture_timezone(runtime_time::zones::UTC);
    let (tx, _rx) = tokio::sync::mpsc::channel(8);

    agent.turn_with_stream("hi", tx).await.expect("streaming turn should succeed");

    let requests = provider.seen_messages();
    let user = final_user_message(&requests[0]);
    assert!(user.content.contains("+00:00 (UTC)"));
    assert!(user.content.ends_with("] hi"));
}

#[allow(dead_code)]
#[expect(clippy::module_inception, reason = "Keep paths used by downstream host tests")]
pub mod tests {
    use async_trait::async_trait;
    use parking_lot::Mutex;
    use std::sync::Arc;

    use crate::agent::Agent;
    use agent_memory::Memory;
    use agent_observability::Observer;
    use model_types::ChatRequest;
    use model_types::Provider;
    use tool_types::Tool;
    use anyhow::Result;

    struct MockProvider {
        responses: Mutex<Vec<model_types::ChatResponse>>,
    }

    #[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
    #[cfg_attr(not(target_arch = "wasm32"), async_trait)]
    impl Provider for MockProvider {
        async fn chat_with_system(
            &self,
            _system_prompt: Option<&str>,
            _message: &str,
            _model: &str,
            _temperature: f64,
        ) -> Result<String> {
            Ok("ok".into())
        }

        async fn chat(
            &self,
            _request: ChatRequest<'_>,
            _model: &str,
            _temperature: f64,
        ) -> Result<model_types::ChatResponse> {
            let mut guard = self.responses.lock();

            if guard.is_empty() {
                return Ok(model_types::ChatResponse {
                    text: Some("done".into()),
                    tool_calls: vec![],
                    usage: None,
                    reasoning_content: None,
                });
            }

            Ok(guard.remove(0))
        }
    }

    struct MockTool;

    #[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
    #[cfg_attr(not(target_arch = "wasm32"), async_trait)]
    impl Tool for MockTool {
        fn name(&self) -> &str {
            "echo"
        }

        fn description(&self) -> &str {
            "echo"
        }

        fn parameters_schema(&self) -> serde_json::Value {
            serde_json::json!({"type": "object"})
        }

        async fn execute(
            &self,
            _args: serde_json::Value,
        ) -> Result<tool_types::ToolResult> {
            Ok(tool_types::ToolResult {
                success: true,
                output: "tool-out".into(),
                error: None,
            })
        }
    }

        pub async fn turn_without_tools_returns_text<H: crate::agent::AgentHost>() {
        let provider = Box::new(MockProvider {
            responses: Mutex::new(vec![model_types::ChatResponse {
                text: Some("hello".into()),
                tool_calls: vec![],
                usage: None,
                reasoning_content: None,
            }]),
        });

        let memory_cfg = agent_config::runtime::MemoryConfig {
            backend: "none".into(),
            ..agent_config::runtime::MemoryConfig::default()
        };
        let mem: Arc<dyn Memory> = Arc::from(
            agent_memory::create_memory(
                &memory_cfg,
                std::path::Path::new("/tmp"),
                None,
            )
            .expect("memory creation should succeed with valid config"),
        );

        let observer: Arc<dyn Observer> =
            Arc::from(agent_observability::NoopObserver {});

        let mut agent = Agent::<H>::builder()
            .provider(provider)
            .tools(vec![Box::new(MockTool)])
            .memory(mem)
            .observer(observer)
            .workspace_dir(std::path::PathBuf::from("/tmp"))
            .build()
            .expect("agent builder should succeed with valid config");

        let response = agent.turn("hi").await.unwrap();

        assert_eq!(response, "hello");
    }

        pub async fn turn_with_native_dispatcher_handles_tool_results_variant<H: crate::agent::AgentHost>() {
        let provider = Box::new(MockProvider {
            responses: Mutex::new(vec![
                model_types::ChatResponse {
                    text: Some(String::new()),
                    tool_calls: vec![model_types::ToolCall {
                        kind: Default::default(),
                        namespace: None,
                        id: "tc1".into(),
                        name: "echo".into(),
                        arguments: "{}".into(),
                    }],
                    usage: None,
                    reasoning_content: None,
                },
                model_types::ChatResponse {
                    text: Some("done".into()),
                    tool_calls: vec![],
                    usage: None,
                    reasoning_content: None,
                },
            ]),
        });

        let memory_cfg = agent_config::runtime::MemoryConfig {
            backend: "none".into(),
            ..agent_config::runtime::MemoryConfig::default()
        };
        let mem: Arc<dyn Memory> = Arc::from(
            agent_memory::create_memory(
                &memory_cfg,
                std::path::Path::new("/tmp"),
                None,
            )
            .expect("memory creation should succeed with valid config"),
        );

        let observer: Arc<dyn Observer> =
            Arc::from(agent_observability::NoopObserver {});

        let mut agent = Agent::<H>::builder()
            .provider(provider)
            .tools(vec![Box::new(MockTool)])
            .memory(mem)
            .observer(observer)
            .workspace_dir(std::path::PathBuf::from("/tmp"))
            .build()
            .expect("agent builder should succeed with valid config");

        let response = agent.turn("hi").await.unwrap();

        assert_eq!(response, "done");

        assert!(agent.history().iter().any(|msg| msg.role == "tool"));
    }
}

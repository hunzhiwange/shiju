use crate::app::agent::agent::dispatcher::NativeToolDispatcher;
use config_agent::AgentDefinitionConfig;
use model_types::{ChatResponse, ToolCall};

use super::helpers::{
    CountingTool, EchoTool, FailingProvider, FailingTool, PanickingTool, ScriptedProvider,
    build_agent_with, build_agent_with_config, text_response, tool_response,
};

#[tokio::test]
async fn turn_executes_single_tool_then_returns() {
    let provider = Box::new(ScriptedProvider::new(vec![
        tool_response(vec![ToolCall {
            kind: Default::default(),
            namespace: None,
            id: "tc1".into(),
            name: "echo".into(),
            arguments: r#"{"message": "hello from tool"}"#.into(),
        }]),
        text_response("I ran the tool"),
    ]));

    let mut agent =
        build_agent_with(provider, vec![Box::new(EchoTool)], Box::new(NativeToolDispatcher));

    let response = agent.turn("run echo").await.unwrap();
    assert!(!response.is_empty(), "Expected non-empty response after tool execution");
}

#[tokio::test]
async fn turn_handles_multi_step_tool_chain() {
    let (counting_tool, count) = CountingTool::new();

    let provider = Box::new(ScriptedProvider::new(vec![
        tool_response(vec![ToolCall {
            kind: Default::default(),
            namespace: None,
            id: "tc1".into(),
            name: "counter".into(),
            arguments: "{}".into(),
        }]),
        tool_response(vec![ToolCall {
            kind: Default::default(),
            namespace: None,
            id: "tc2".into(),
            name: "counter".into(),
            arguments: "{}".into(),
        }]),
        tool_response(vec![ToolCall {
            kind: Default::default(),
            namespace: None,
            id: "tc3".into(),
            name: "counter".into(),
            arguments: "{}".into(),
        }]),
        text_response("Done after 3 calls"),
    ]));

    let mut agent =
        build_agent_with(provider, vec![Box::new(counting_tool)], Box::new(NativeToolDispatcher));

    let response = agent.turn("count 3 times").await.unwrap();
    assert!(!response.is_empty(), "Expected non-empty response after multi-step chain");
    assert_eq!(*count.lock().unwrap(), 3);
}

#[tokio::test]
async fn turn_bails_out_at_max_iterations() {
    let max_iters = 3;
    let mut responses = Vec::new();
    for i in 0..max_iters + 5 {
        responses.push(tool_response(vec![ToolCall {
            kind: Default::default(),
            namespace: None,
            id: format!("tc{i}"),
            name: "echo".into(),
            arguments: r#"{"message": "loop"}"#.into(),
        }]));
    }

    let provider = Box::new(ScriptedProvider::new(responses));

    let config =
        AgentDefinitionConfig { max_iterations: max_iters, ..AgentDefinitionConfig::default() };

    let mut agent = build_agent_with_config(provider, vec![Box::new(EchoTool)], config);

    let result = agent.turn("infinite loop").await;
    assert!(result.is_err());
    let err = result.unwrap_err().to_string();
    assert!(err.contains("maximum tool iterations"), "Expected max iterations error, got: {err}");
}

#[tokio::test]
async fn turn_handles_unknown_tool_gracefully() {
    let provider = Box::new(ScriptedProvider::new(vec![
        tool_response(vec![ToolCall {
            kind: Default::default(),
            namespace: None,
            id: "tc1".into(),
            name: "nonexistent_tool".into(),
            arguments: "{}".into(),
        }]),
        text_response("I couldn't find that tool"),
    ]));

    let mut agent =
        build_agent_with(provider, vec![Box::new(EchoTool)], Box::new(NativeToolDispatcher));

    let response = agent.turn("use nonexistent").await.unwrap();
    assert!(!response.is_empty(), "Expected non-empty response after unknown tool recovery");

    let has_tool_result = agent
        .history()
        .iter()
        .any(|msg| msg.role == "tool" && msg.content.contains("Unknown tool"));
    assert!(has_tool_result, "Expected tool result with 'Unknown tool' message");
}

#[tokio::test]
async fn turn_recovers_from_tool_failure() {
    let provider = Box::new(ScriptedProvider::new(vec![
        tool_response(vec![ToolCall {
            kind: Default::default(),
            namespace: None,
            id: "tc1".into(),
            name: "fail".into(),
            arguments: "{}".into(),
        }]),
        text_response("Tool failed but I recovered"),
    ]));

    let mut agent =
        build_agent_with(provider, vec![Box::new(FailingTool)], Box::new(NativeToolDispatcher));

    let response = agent.turn("try failing tool").await.unwrap();
    assert!(!response.is_empty(), "Expected non-empty response after tool failure recovery");
}

#[tokio::test]
async fn turn_recovers_from_tool_error() {
    let provider = Box::new(ScriptedProvider::new(vec![
        tool_response(vec![ToolCall {
            kind: Default::default(),
            namespace: None,
            id: "tc1".into(),
            name: "panicker".into(),
            arguments: "{}".into(),
        }]),
        text_response("I recovered from the error"),
    ]));

    let mut agent =
        build_agent_with(provider, vec![Box::new(PanickingTool)], Box::new(NativeToolDispatcher));

    let response = agent.turn("try panicking").await.unwrap();
    assert!(!response.is_empty(), "Expected non-empty response after tool error recovery");
}

#[tokio::test]
async fn turn_propagates_provider_error() {
    let mut agent =
        build_agent_with(Box::new(FailingProvider), vec![], Box::new(NativeToolDispatcher));

    let result = agent.turn("hello").await;
    assert!(result.is_err(), "Expected provider error to propagate");
}

#[tokio::test]
async fn turn_preserves_text_alongside_tool_calls() {
    let provider = Box::new(ScriptedProvider::new(vec![
        ChatResponse {
            text: Some("Let me check...".into()),
            tool_calls: vec![ToolCall {
                kind: Default::default(),
                namespace: None,
                id: "tc1".into(),
                name: "echo".into(),
                arguments: r#"{"message": "hi"}"#.into(),
            }],
            usage: None,
            reasoning_content: None,
        },
        text_response("Here are the results"),
    ]));

    let mut agent =
        build_agent_with(provider, vec![Box::new(EchoTool)], Box::new(NativeToolDispatcher));

    let response = agent.turn("check something").await.unwrap();
    assert!(!response.is_empty(), "Expected non-empty final response after mixed text+tool");

    let has_intermediate = agent
        .history()
        .iter()
        .any(|msg| msg.role == "assistant" && msg.content.contains("Let me check"));
    assert!(has_intermediate, "Intermediate text should be in history");
}

#[tokio::test]
async fn turn_handles_multiple_tools_in_one_response() {
    let (counting_tool, count) = CountingTool::new();

    let provider = Box::new(ScriptedProvider::new(vec![
        tool_response(vec![
            ToolCall {
                kind: Default::default(),
                namespace: None,
                id: "tc1".into(),
                name: "counter".into(),
                arguments: "{}".into(),
            },
            ToolCall {
                kind: Default::default(),
                namespace: None,
                id: "tc2".into(),
                name: "counter".into(),
                arguments: "{}".into(),
            },
            ToolCall {
                kind: Default::default(),
                namespace: None,
                id: "tc3".into(),
                name: "counter".into(),
                arguments: "{}".into(),
            },
        ]),
        text_response("All 3 done"),
    ]));

    let mut agent =
        build_agent_with(provider, vec![Box::new(counting_tool)], Box::new(NativeToolDispatcher));

    let response = agent.turn("batch").await.unwrap();
    assert!(!response.is_empty(), "Expected non-empty response after multi-tool batch");
    assert_eq!(*count.lock().unwrap(), 3, "All 3 tools should have been called");
}

#[tokio::test]
async fn system_prompt_injected_on_first_turn() {
    let provider = Box::new(ScriptedProvider::new(vec![text_response("ok")]));
    let mut agent =
        build_agent_with(provider, vec![Box::new(EchoTool)], Box::new(NativeToolDispatcher));

    assert!(agent.history().is_empty(), "History should start empty");

    let _ = agent.turn("hi").await.unwrap();

    let first = &agent.history()[0];
    assert_eq!(first.role, "system", "First history entry should be system prompt");
}

#[tokio::test]
async fn system_prompt_not_duplicated_on_second_turn() {
    let provider =
        Box::new(ScriptedProvider::new(vec![text_response("first"), text_response("second")]));
    let mut agent =
        build_agent_with(provider, vec![Box::new(EchoTool)], Box::new(NativeToolDispatcher));

    let _ = agent.turn("hi").await.unwrap();
    let _ = agent.turn("hello again").await.unwrap();

    let system_count = agent.history().iter().filter(|msg| msg.role == "system").count();
    assert_eq!(system_count, 1, "System prompt should appear exactly once");
}

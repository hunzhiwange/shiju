use crate::app::agent::agent::dispatcher::NativeToolDispatcher;
use config_agent::AgentDefinitionConfig;
use model_types::{ChatMessage, ToolCall};

use super::helpers::{
    EchoTool, ScriptedProvider, build_agent_with, build_agent_with_config, text_response,
    tool_response,
};

#[tokio::test]
async fn history_trims_after_max_messages() {
    let max_history = 6;
    let mut responses = vec![];
    for _ in 0..max_history + 5 {
        responses.push(text_response("ok"));
    }

    let provider = Box::new(ScriptedProvider::new(responses));
    let config = AgentDefinitionConfig {
        max_history_messages: max_history,
        ..AgentDefinitionConfig::default()
    };

    let mut agent = build_agent_with_config(provider, vec![], config);

    for i in 0..max_history + 5 {
        let _ = agent.turn(&format!("msg {i}")).await.unwrap();
    }

    assert!(
        agent.history().len() <= max_history + 1,
        "History length {} exceeds max {} + 1 (system)",
        agent.history().len(),
        max_history,
    );

    let first = &agent.history()[0];
    assert_eq!(first.role, "system");
}

#[tokio::test]
async fn history_contains_all_expected_entries_after_tool_loop() {
    let provider = Box::new(ScriptedProvider::new(vec![
        tool_response(vec![ToolCall {
            kind: Default::default(),
            namespace: None,
            id: "tc1".into(),
            name: "echo".into(),
            arguments: r#"{"message": "tool-out"}"#.into(),
        }]),
        text_response("final answer"),
    ]));

    let mut agent =
        build_agent_with(provider, vec![Box::new(EchoTool)], Box::new(NativeToolDispatcher));

    let _ = agent.turn("test").await.unwrap();

    let history = agent.history();
    assert!(history.len() >= 5, "Expected at least 5 history entries, got {}", history.len());

    assert_eq!(history[0].role, "system");
    assert_eq!(history[1].role, "user");
    assert!(history.iter().any(|m| m.role == "tool"));
    assert!(
        history.iter().any(|m| m.role == "assistant" && m.content == "final answer"),
        "history should contain final assistant answer"
    );
}

#[tokio::test]
async fn multi_turn_maintains_growing_history() {
    let provider = Box::new(ScriptedProvider::new(vec![
        text_response("response 1"),
        text_response("response 2"),
        text_response("response 3"),
    ]));

    let mut agent = build_agent_with(provider, vec![], Box::new(NativeToolDispatcher));

    let r1 = agent.turn("msg 1").await.unwrap();
    let len_after_1 = agent.history().len();

    let r2 = agent.turn("msg 2").await.unwrap();
    let len_after_2 = agent.history().len();

    let r3 = agent.turn("msg 3").await.unwrap();
    let len_after_3 = agent.history().len();

    assert_eq!(r1, "response 1");
    assert_eq!(r2, "response 2");
    assert_eq!(r3, "response 3");

    assert!(len_after_2 > len_after_1, "History should grow after turn 2");
    assert!(len_after_3 > len_after_2, "History should grow after turn 3");
}

#[tokio::test]
async fn clear_history_resets_conversation() {
    let provider =
        Box::new(ScriptedProvider::new(vec![text_response("first"), text_response("second")]));

    let mut agent = build_agent_with(provider, vec![], Box::new(NativeToolDispatcher));

    let _ = agent.turn("hi").await.unwrap();
    assert!(!agent.history().is_empty());

    agent.clear_history();
    assert!(agent.history().is_empty());

    let _ = agent.turn("hello again").await.unwrap();
    assert!(matches!(
        &agent.history()[0],
        ChatMessage { role, .. } if role == "system"
    ));
}

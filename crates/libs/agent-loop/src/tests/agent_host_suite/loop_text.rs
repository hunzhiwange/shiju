use crate::app::agent::agent::dispatcher::{NativeToolDispatcher, XmlToolDispatcher};
use model_types::ChatResponse;

use super::helpers::{
    EchoTool, ScriptedProvider, build_agent_with, text_response, xml_tool_response,
};

#[tokio::test]
async fn turn_returns_text_when_no_tools_called() {
    let provider = Box::new(ScriptedProvider::new(vec![text_response("Hello world")]));

    let mut agent =
        build_agent_with(provider, vec![Box::new(EchoTool)], Box::new(NativeToolDispatcher));

    let response = agent.turn("hi").await.unwrap();

    assert!(!response.is_empty(), "Expected non-empty text response from provider");
}

#[tokio::test]
async fn xml_dispatcher_parses_and_loops() {
    let provider = Box::new(ScriptedProvider::new(vec![
        xml_tool_response("echo", r#"{"message": "xml-test"}"#),
        text_response("XML tool completed"),
    ]));

    let mut agent =
        build_agent_with(provider, vec![Box::new(EchoTool)], Box::new(XmlToolDispatcher));

    let response = agent.turn("test xml").await.unwrap();

    assert!(!response.is_empty(), "Expected non-empty response from XML dispatcher");
}

#[tokio::test]
async fn turn_handles_empty_text_response() {
    let provider = Box::new(ScriptedProvider::new(vec![ChatResponse {
        text: Some(String::new()),
        tool_calls: vec![],
        usage: None,
        reasoning_content: None,
    }]));

    let mut agent = build_agent_with(provider, vec![], Box::new(NativeToolDispatcher));

    let response = agent.turn("hi").await.unwrap();

    assert!(response.is_empty());
}

#[tokio::test]
async fn turn_handles_none_text_response() {
    let provider = Box::new(ScriptedProvider::new(vec![ChatResponse {
        text: None,
        tool_calls: vec![],
        usage: None,
        reasoning_content: None,
    }]));

    let mut agent = build_agent_with(provider, vec![], Box::new(NativeToolDispatcher));

    let response = agent.turn("hi").await.unwrap();

    assert!(response.is_empty());
}

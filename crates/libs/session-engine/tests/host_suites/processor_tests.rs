use super::*;

#[allow(dead_code)]
mod tests {
    use super::*;
    use crate::app::agent::session::session::{Role, Session};
    use crate::app::agent::tools::ToolRuntimeContext;













    #[test]
    fn query_tool_call_detected() {
        let q = r#"
            please do this
            /todoread {}
            "#;

        assert!(utils::query_has_any_tool_calls(q));
        assert!(!utils::query_has_any_tool_calls("just text"));
    }

    #[test]
    fn parse_tool_at_ignores_incomplete_json_blocks() {
        let lines = vec!["/batch", "{", "\"tool_calls\": []"];
        let allowed = allowed_tool_ids(None);

        assert!(utils::parse_tool_at(&lines, 0, &allowed).is_none());
    }

    #[test]
    fn parse_tool_at_ignores_invalid_json_on_same_line() {
        let lines = vec!["/batch {", "}"];
        let allowed = allowed_tool_ids(None);

        assert!(utils::parse_tool_at(&lines, 0, &allowed).is_none());
    }

    #[test]
    fn parse_tool_at_accepts_valid_json_on_same_line() {
        let lines = vec!["/batch {\"tool_calls\":[]}"];
        let allowed = allowed_tool_ids(None);

        let out = utils::parse_tool_at(&lines, 0, &allowed);

        assert!(out.is_some());

        let (name, input, consumed) = out.unwrap();

        assert_eq!(name, "batch");
        assert_eq!(consumed, 1);

        let v = serde_json::from_str::<serde_json::Value>(&input).unwrap();
        assert!(v.get("tool_calls").is_some());
    }

    #[test]
    fn parse_tool_at_read_recovers_mention_after_malformed_block() {
        let lines = vec![
            "/read",
            "[\"error\": \"The read tool was called with invalid arguments: missing required field 'fil\"",
            "Please rewrite the input so it satisfies the expected schema.",
            "\"input\":\"n\"",
            "\"status\":\"completed\"",
            "@src/app/agent/tools/todo.rs",
        ];
        let allowed = allowed_tool_ids(None);

        let out = utils::parse_tool_at(&lines, 0, &allowed);

        assert!(out.is_some());

        let (name, input, consumed) = out.unwrap();

        assert_eq!(name, "read");
        assert_eq!(input, "src/app/agent/tools/todo.rs");
        assert_eq!(consumed, 6);
    }

    #[test]
    fn inline_tool_execution_appends_tool_context_back_to_llm_messages() {
        let workspace = tempfile::tempdir().expect("temp workspace should be created");
        std::fs::write(workspace.path().join("style.css"), "body { color: black; }\n")
            .expect("style.css should be written");

        let mut session = Session::new("inline-tool-session".to_string());
        let ctx = ToolRuntimeContext::new(
            "inline-tool-session",
            Some(workspace.path().to_string_lossy().to_string()),
        );
        let allowed = allowed_tool_ids(None);
        let mut tool_state = ToolSessionState::default();
        let mut ran_tool = false;
        let start_index = session.messages.len();

        let assistant_text = utils::ingest_assistant_answer(
            &mut session,
            "先读取样式文件\n/file_read {\"path\":\"style.css\"}",
            &ctx,
            &allowed,
            &mut |_event| true,
            &mut ran_tool,
            &mut tool_state,
        );

        assert!(ran_tool);

        let mut llm_messages = Vec::new();
        llm_messages::extend_llm_messages_from_session_range(
            &mut llm_messages,
            &session,
            start_index,
        );

        let inline_text = assistant_text.trim();
        assert_eq!(inline_text, "先读取样式文件");
        if !inline_text.is_empty() {
            session.push(Role::Assistant, inline_text.to_string());
            llm_messages.push(utils::assistant_message_with_reasoning(inline_text, ""));
        }

        assert_eq!(llm_messages.len(), 3);
        assert_eq!(llm_messages[0].get("role").and_then(|value| value.as_str()), Some("assistant"));
        assert!(
            llm_messages[0]
                .get("content")
                .and_then(|value| value.as_str())
                .is_some_and(|content| content.contains("/file_read"))
        );
        assert!(
            llm_messages[1]
                .get("content")
                .and_then(|value| value.as_str())
                .is_some_and(|content| content.contains("tool file_read"))
        );
        assert!(
            llm_messages[2]
                .get("content")
                .and_then(|value| value.as_str())
                .is_some_and(|content| content.contains("先读取样式文件"))
        );
    }






}

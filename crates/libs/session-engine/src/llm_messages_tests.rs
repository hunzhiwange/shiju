use super::*;
use crate::session_memory::{Message, Role, Session};
use serde_json::json;

fn message(role: Role, content: &str) -> Message {
    Message { role, content: content.to_string() }
}

fn session_with_roles() -> Session {
    Session {
        id: "session-1".to_string(),
        messages: vec![
            message(Role::System, "system prompt"),
            message(Role::User, "user turn"),
            message(Role::Assistant, "assistant turn"),
            message(Role::Tool, "tool result"),
        ],
    }
}

#[test]
fn session_message_to_llm_message_maps_all_roles() {
    assert_eq!(
        session_message_to_llm_message(&message(Role::User, "hello")),
        Some(json!({"role": "user", "content": "hello"}))
    );
    assert_eq!(
        session_message_to_llm_message(&message(Role::Assistant, "hi")),
        Some(json!({"role": "assistant", "content": "hi"}))
    );
    assert_eq!(
        session_message_to_llm_message(&message(Role::System, "rules")),
        Some(json!({"role": "system", "content": "rules"}))
    );
    assert_eq!(
        session_message_to_llm_message(&message(Role::Tool, "tool output")),
        Some(json!({"role": "assistant", "content": "tool output"}))
    );
}

#[test]
fn session_messages_to_llm_messages_preserves_order_and_content() {
    let converted = session_messages_to_llm_messages(&session_with_roles());

    assert_eq!(
        converted,
        vec![
            json!({"role": "system", "content": "system prompt"}),
            json!({"role": "user", "content": "user turn"}),
            json!({"role": "assistant", "content": "assistant turn"}),
            json!({"role": "assistant", "content": "tool result"}),
        ]
    );
}

#[test]
fn extend_llm_messages_from_session_range_appends_tail_only() {
    let session = session_with_roles();
    let mut llm_messages = vec![json!({"role": "system", "content": "existing"})];

    extend_llm_messages_from_session_range(&mut llm_messages, &session, 2);

    assert_eq!(
        llm_messages,
        vec![
            json!({"role": "system", "content": "existing"}),
            json!({"role": "assistant", "content": "assistant turn"}),
            json!({"role": "assistant", "content": "tool result"}),
        ]
    );
}

#[test]
fn extend_llm_messages_from_session_range_allows_start_past_end() {
    let session = session_with_roles();
    let mut llm_messages = vec![json!({"role": "user", "content": "existing"})];

    extend_llm_messages_from_session_range(&mut llm_messages, &session, usize::MAX);

    assert_eq!(llm_messages, vec![json!({"role": "user", "content": "existing"})]);
}

#[test]
fn restored_shell_history_keeps_one_copy_of_each_result_and_surrounding_text() {
    let result = json!({"process_id":"p1","state":"exited","output":"第一行\n第二行"});
    let card = json!({
        "input":"{}", "title":"bash", "status":"completed",
        "metadata":result, "output":result.to_string()
    });
    let text = format!("before\ntool bash\n{card}\nbetween\ntool bash_wait\n{card}\nafter\n");
    let mut history = vec![json!({"role":"assistant","content":text})];
    deduplicate_shell_history(&mut history);

    let compact = json!({
        "input":"{}", "title":"bash", "status":"completed", "output":result.to_string()
    });
    let content = history[0]["content"].as_str().unwrap();
    let lines: Vec<_> = content.lines().collect();
    assert_eq!(serde_json::from_str::<Value>(lines[2]).unwrap(), compact);
    assert_eq!(serde_json::from_str::<Value>(lines[5]).unwrap(), compact);
    assert_eq!(
        content,
        format!("before\ntool bash\n{}\nbetween\ntool bash_wait\n{}\nafter\n", lines[2], lines[5])
    );
    assert!(content.len() < text.len());
}

#[test]
fn shell_history_preserves_distinct_metadata_and_non_card_content() {
    let result = json!({"process_id":"p1","output":"text"});
    let card = json!({
        "status":"completed","input":"{}", "metadata":result,"output":result.to_string()
    });
    let mut distinct = card.clone();
    distinct["metadata"]["extra"] = json!(true);
    let text = format!("tool bash\n{card}");
    let mut history = vec![
        json!({"role":"user","content":text}),
        json!({"role":"tool","content":text}),
        json!({"role":"assistant","tool_calls":[{"id":"1"}],"content":text}),
        json!({"role":"assistant","content":format!("tool bash\n{distinct}")}),
        json!({"role":"assistant","content":format!("tool other\n{card}\nexample {text}")}),
        json!({"role":"assistant","content":"tool bash\n{malformed\n"}),
    ];
    let original = history.clone();
    deduplicate_shell_history(&mut history);
    assert_eq!(history, original);
}

#[test]
fn session_protocol_injects_agents_and_skills_on_every_desktop_step() {
    let instructions = vec![session_instructions::Resolved {
        filepath: "/workspace/AGENTS.md".to_string(),
        content: "Instructions from: /workspace/AGENTS.md\nFollow the protocol.".to_string(),
        sources: Vec::new(),
        diagnostics: Vec::new(),
    }];
    let history = vec![json!({"role": "user", "content": "real history"})];
    let invoked = vec![
        json!({"role": "user", "content": "<system-reminder>Skill is active.</system-reminder>"}),
    ];
    let listing = Some(
        json!({"role": "user", "content": "<system-reminder>Available skills: rustcodegraph</system-reminder>"}),
    );

    let first = super::assemble_session_protocol_messages(
        &history,
        &instructions,
        &invoked,
        listing.clone(),
    );
    let next =
        super::assemble_session_protocol_messages(&history, &instructions, &invoked, listing);

    for messages in [&first, &next] {
        assert_eq!(messages[0], invoked[0]);
        assert_eq!(
            messages[1]["content"],
            "<system-reminder>Available skills: rustcodegraph</system-reminder>"
        );
        assert!(messages[2]["content"].as_str().is_some_and(|content| {
            content.contains("AGENTS.md loaded for this request")
                && content.contains("Follow the protocol.")
        }));
        assert_eq!(messages[2]["role"], "system");
        assert_eq!(messages[3], history[0]);
    }
}

#[test]
fn assemble_session_protocol_messages_tracks_context_sources() {
    let user_source = json!({
        "kind": "user",
        "rpcId": "desktop-request-42",
        "clientTimeZone": "Asia/Shanghai",
    });
    let mut history = vec![json!({"role": "user", "content": "current question"})];
    super::annotate_current_user_source(&mut history, user_source.clone());
    let listing = Some(super::sourced_protocol_message(
        json!({
            "role": "user",
            "content": "<system-reminder>Available skills: rustcodegraph</system-reminder>"
        }),
        super::context_message_source("skill_catalog", &["rustcodegraph".to_string()]),
    ));

    let messages =
        super::assemble_session_protocol_messages_with_sources(&history, &[], &[], listing);

    assert_eq!(
        messages.message_sources[0],
        json!({
            "kind": "context",
            "form": "skill_catalog",
            "entries": ["rustcodegraph"],
        })
    );
    assert_eq!(messages.message_sources[1], user_source);
    assert!(messages[0].get("_vw_source").is_none());
    assert!(messages[0].get("source").is_none());
    assert!(messages[1].get("_vw_source").is_none());
    assert!(messages[1].get("source").is_none());
}

#[test]
fn session_protocol_places_agents_immediately_before_current_user_turn() {
    let instructions = vec![session_instructions::Resolved {
        filepath: "/workspace/AGENTS.md".to_string(),
        content: "Instructions from: /workspace/AGENTS.md\nCURRENT_PROTOCOL".to_string(),
        sources: Vec::new(),
        diagnostics: Vec::new(),
    }];
    let history = vec![
        json!({"role": "user", "content": "old question"}),
        json!({"role": "assistant", "content": "old answer"}),
        json!({"role": "user", "content": "current question"}),
    ];

    let messages = super::assemble_session_protocol_messages(
        &history,
        &instructions,
        &[json!({"role": "user", "content": "<system-reminder>Skill active</system-reminder>"})],
        Some(
            json!({"role": "user", "content": "<system-reminder>Skill listing</system-reminder>"}),
        ),
    );

    assert_eq!(&messages[..2], &history[..2]);
    assert_eq!(messages[2]["content"], "<system-reminder>Skill active</system-reminder>");
    assert_eq!(messages[3]["content"], "<system-reminder>Skill listing</system-reminder>");
    assert!(messages[4]["content"].as_str().is_some_and(|content| {
        content.contains("AGENTS.md") && content.contains("CURRENT_PROTOCOL")
    }));
    assert_eq!(messages[4]["role"], "system");
    assert_eq!(messages[5], history[2]);
}

#[test]
fn native_tool_search_history_embedded_card_preserves_text_and_excludes_user_input() {
    let pair = json!([
        {"type":"tool_search_call","call_id":"card-id","execution":"client","arguments":{"query":"ledger"}},
        {"type":"tool_search_output","call_id":"card-id","execution":"client","status":"completed","tools":[]}
    ]);
    let card = format!("before\ntool tool_search\n{}\nafter", json!({"_vw_native_history":pair}));
    let assistant = Message { role: Role::Assistant, content: card.clone() };
    let projected = super::session_message_to_llm_messages(&assistant);
    assert_eq!(projected.len(), 4);
    assert_eq!(projected[0]["content"], "before\n");
    assert_eq!(projected[1]["role"], "native");
    assert_eq!(projected[2]["role"], "native");
    assert_eq!(projected[3]["content"], "\nafter");
    let user = Message { role: Role::User, content: card.clone() };
    assert_eq!(
        super::session_message_to_llm_messages(&user),
        vec![json!({"role":"user", "content":card})]
    );
}

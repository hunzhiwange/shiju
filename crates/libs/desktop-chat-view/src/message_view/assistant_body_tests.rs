use super::ParsedChatBlock;
use super::assistant_body::deduped_tool_last_indices;
use super::permission_card::should_highlight_pending_permission_tool;

#[test]
fn pending_permission_highlight_matches_active_request_or_direct_target() {
    assert!(should_highlight_pending_permission_tool(None, None, true));
    assert!(should_highlight_pending_permission_tool(Some("req-1"), Some("req-1"), false));
    assert!(!should_highlight_pending_permission_tool(Some("req-1"), Some("req-2"), false));
    assert!(!should_highlight_pending_permission_tool(Some("req-1"), None, false));
    assert!(!should_highlight_pending_permission_tool(None, None, false));
}

#[test]
fn deduped_tool_last_indices_ignores_invalid_and_explore_blocks() {
    let blocks = vec![
        ParsedChatBlock::Text { content: "before".to_string() },
        ParsedChatBlock::Tool {
            raw: "tool read\n{\"input\":\"{\\\"filePath\\\":\\\"/tmp/a.rs\\\"}\",\"status\":\"completed\"}"
                .to_string(),
        },
        ParsedChatBlock::Tool { raw: "not a tool".to_string() },
        ParsedChatBlock::Tool {
            raw: "tool bash\n{\"input\":\"echo first\",\"status\":\"completed\"}".to_string(),
        },
        ParsedChatBlock::Tool {
            raw: "tool shell\n{\"input\":\"echo first\",\"status\":\"completed\"}".to_string(),
        },
    ];

    let last = deduped_tool_last_indices(&blocks);

    assert_eq!(last.len(), 1);
    assert_eq!(last.get("bash:echo first"), Some(&4));
}

#[test]
fn file_list_tool_is_hidden_only_immediately_after_exploration() {
    use super::assistant_body::{BodyPart, assistant_body_sequence};
    let blocks = [
        ParsedChatBlock::Tool { raw: "tool bash\n{\"input\":\"first\",\"output\":\"- a.rs\"}".into() },
        ParsedChatBlock::Tool { raw: "tool grep\n{}".into() },
        ParsedChatBlock::Tool { raw: "tool bash\n{\"input\":\"second\",\"output\":\"- b.rs\"}".into() },
        ParsedChatBlock::Tool { raw: "tool bash\n{\"input\":\"third\",\"output\":\"- c.rs\"}".into() },
    ];
    let tools: Vec<_> = assistant_body_sequence(&blocks, &[], &[], 0)
        .into_iter()
        .filter_map(|part| match part {
            BodyPart::Tool { tool_idx, .. } => Some(tool_idx),
            _ => None,
        })
        .collect();
    assert_eq!(tools, [0, 3]);
}

#[test]
fn turn_change_card_follows_only_final_assistant_and_keeps_original_scope() {
    use super::assistant_body::change_card_turn;
    use desktop_session::session_gateway::changes::{CardAction, ChangeContext};
    use session_ui_types::{ChatMessage, ChatRole::*};
    let chat: Vec<_> = [
        (User, "edit"),
        (Assistant, "tool edit"),
        (Tool, "ok"),
        (Assistant, "tool write"),
        (Tool, "ok"),
        (Assistant, "done"),
        (System, "status"),
        (User, "next"),
        (Assistant, "reply"),
    ]
    .into_iter()
    .map(|(role, content)| ChatMessage {
        role,
        content: content.into(),
        model: None,
        think_timing: vec![],
        processing_timing: None,
    })
    .collect();
    let mut ids = vec![None; chat.len()];
    ids[0] = Some("first".into());
    ids[7] = Some("second".into());
    let cards: Vec<_> =
        (0..chat.len()).filter_map(|idx| change_card_turn(&chat, &ids, idx)).collect();
    assert_eq!(cards, ["first", "second"]);
    let ctx = ChangeContext {
        session_id: "s".into(),
        directory: None,
        user_generation: 1,
        open_generation: 2,
    };
    let click = super::contracts::open_change_card(&ctx, cards[0], Some("file-id"));
    assert!(matches!(click, CardAction::Open { context, turn, file: Some(file) }
        if context == ctx && turn == "first" && file == "file-id"));
    ids[7] = None;
    assert_eq!(change_card_turn(&chat, &ids, 8), None);
}

#[test]
fn turn_change_card_hides_empty_lists_and_preserves_unknown_counts() {
    use super::contracts::*;
    use desktop_session::session_gateway::changes::{
        SessionChangeCounts, SessionChangeCoverage::*,
    };
    for coverage in [Complete, Partial, Unavailable] {
        assert!(!show_change_card(coverage, 0));
        assert_eq!(change_card_height(0, false, coverage), 0.0);
        assert!(show_change_card(coverage, 1));
        assert!(change_card_height(1, false, coverage) > 0.0);
    }
    assert!(change_card_height(8, true, Complete) > change_card_height(8, false, Complete));
    assert_eq!(change_card_height(8, false, Complete), change_card_height(20, false, Complete));
    let counts = Some(SessionChangeCounts { additions: 4, deletions: 2 });
    assert_eq!(
        change_total([counts, counts]),
        Some(SessionChangeCounts { additions: 8, deletions: 4 })
    );
    assert_eq!(change_total([counts, None]), None);
}

#[test]
fn turn_change_card_preview_respects_hunk_offsets_and_unicode() {
    use desktop_chat_tools::tools::apply_patch_preview::numbered_preview_lines;
    let diff = "--- a/文件\n+++ b/文件\n@@ -7,2 +9,2 @@\n 保留\n-旧\n+新\n@@ -21 +25 @@\n--- old\n+++ new\n";
    assert_eq!(
        numbered_preview_lines(diff).collect::<Vec<_>>(),
        [(9, " 保留"), (8, "-旧"), (10, "+新"), (21, "--- old"), (25, "+++ new"),]
    );
}

#[test]
fn chat_knowledge_display_source_button_and_status() {
    use super::assistant_body::*;
    use desktop_session::knowledge::*;
    let mut answer = Answer::default();
    answer.metadata("m",serde_json::json!({"knowledge_retrieval":"failed","knowledge_sources":[
        {"number":2,"dataset_id":"d","document_id":"first","chunk_id":"c","title":"Same","location":"p2"},
        {"number":7,"dataset_id":"d","document_id":"second","chunk_id":"c","title":"Same","location":"p2"}
    ]}).as_object().unwrap());
    let (label, target) = super::knowledge_sources::source_row(
        desktop_i18n::I18n::new(config_ui::DesktopLocale::English),
        "m",
        &answer.sources[1],
    );
    assert_eq!(label, "[7] Same");
    assert_eq!(target.answer, "m");
    assert!(target.source.matches("d", "second", "c"));
    assert!(!target.source.matches("d", "first", "c"));
    assert_eq!(
        retrieval_label(config_ui::DesktopLocale::English, answer.status.as_ref().unwrap()),
        "Knowledge search failed"
    );
}

#[test]
fn collab_36_one_user_anchor_survives_prepend_and_persistence() {
    use super::assistant_body::collaboration_row;
    let roles = [true, false, true, false];
    let mut ids = vec![Some("first".into()), None, None, None];
    let find = |ids: &[Option<String>], turn, active| {
        collaboration_row(roles.iter().copied(), ids, turn, active)
    };
    assert_eq!(find(&ids, "second", true), Some(2));
    assert_eq!(find(&ids, "first", true), Some(0));
    ids[2] = Some("second".into());
    assert_eq!(find(&ids, "second", false), Some(2));
    assert_eq!(find(&ids, "deleted", true), None);
    assert_eq!(collaboration_row([true, false].into_iter(), &ids[2..], "second", false), Some(0));
}

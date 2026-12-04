// 宿主保留依据：生命周期消息关联聊天渲染缓存、模型、权限、滚动位置及运行时状态，保留跨域投影契约。
//! 覆盖项目会话生命周期逻辑，验证打开、加载和重置流程。
//!
//! 注释聚焦模块职责、消息边界和失败处理方式，帮助维护者在不改变逻辑的前提下理解代码。

use super::lifecycle::loaded_chat_from_gateway_messages;
use crate::app::models::{ChatRenderCacheEntry, ChatRole};
use message_types as agent_message;
use serde_json::json;

fn app() -> crate::app::App {
    crate::app::App::new().0
}

#[test]
fn stale_stream_ui_phase_is_ignored() {
    let mut app = app();
    let session_id = "session-1".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat = vec![crate::app::models::ChatMessage {
        role: ChatRole::Assistant,
        content: "current tail".to_string(),
        model: None,
        think_timing: Vec::new(),
        processing_timing: None,
    }];
    app.chat_view.chat_render_cache.insert(
        0,
        ChatRenderCacheEntry {
            content_hash: 77,
            display_text: "kept".to_string(),
            ..ChatRenderCacheEntry::default()
        },
    );
    let phase = crate::app::session::prepare_chat_ui_message_phase(&app.chat_view.chat[0], 0, false);
    app.get_session_runtime_mut(&session_id).stream_tail_state.advance_ui_generation();

    let task = super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionUiPrepared {
            session_id,
            stream_generation: Some(0),
            phase,
        },
    );

    assert!(task.is_some());
    assert_eq!(app.chat_view.chat_render_cache[&0].content_hash, 77);
    assert_eq!(app.chat_view.chat_render_cache[&0].display_text, "kept");
}

fn session_info(id: &str, title: &str, directory: &str) -> session_info::Info {
    session_info::Info {
        id: id.to_string(),
        slug: id.to_string(),
        project_id: "project".to_string(),
        directory: directory.to_string(),
        parent_id: None,
        summary: None,
        share: None,
        title: title.to_string(),
        version: "1".to_string(),
        time: session_info::TimeInfo { created: 1, updated: 1, compacting: None, archived: None },
        permission: None,
        fork_execution_started: None,
        revert: None,
    }
}

fn user_info(id: &str) -> agent_message::Info {
    agent_message::Info::User(Box::new(agent_message::UserInfo {
        id: id.to_string(),
        session_id: "session-1".to_string(),
        time: agent_message::UserTime { created: 5 },
        summary: None,
        agent: "default".to_string(),
        model: agent_message::ModelRef {
            provider_id: "provider-a".to_string(),
            model_id: "model-a".to_string(),
        },
        system: None,
        tools: None,
        variant: None,
    }))
}

fn assistant_info(id: &str) -> agent_message::Info {
    agent_message::Info::Assistant(Box::new(agent_message::AssistantInfo {
        id: id.to_string(),
        session_id: "session-1".to_string(),
        time: agent_message::AssistantTime {
            created: 10,
            completed: Some(20),
            processing_elapsed_ms: Some(8),
            llm_elapsed_ms: None,
        },
        error: None,
        parent_id: "user-1".to_string(),
        model_id: "model-a".to_string(),
        provider_id: "provider-a".to_string(),
        mode: "chat".to_string(),
        agent: "default".to_string(),
        path: agent_message::PathInfo { cwd: "/tmp".to_string(), root: "/tmp".to_string() },
        summary: None,
        cost: 0.0,
        tokens: agent_message::TokenInfo {
            total: None,
            input: 0,
            output: 0,
            reasoning: 0,
            cache: agent_message::TokenCacheInfo { read: 0, write: 0 },
        },
        variant: None,
        finish: None,
    }))
}

fn user_info_at(id: &str, created: u64) -> agent_message::Info {
    let mut info = user_info(id);
    if let agent_message::Info::User(user) = &mut info {
        user.time.created = created;
    }
    info
}

fn assistant_info_at(id: &str, created: u64) -> agent_message::Info {
    let mut info = assistant_info(id);
    if let agent_message::Info::Assistant(assistant) = &mut info {
        assistant.time.created = created;
        assistant.time.completed = Some(created.saturating_add(5));
    }
    info
}

fn assistant_info_at_with_parent(id: &str, parent_id: &str, created: u64) -> agent_message::Info {
    let mut info = assistant_info_at(id, created);
    if let agent_message::Info::Assistant(assistant) = &mut info {
        assistant.parent_id = parent_id.to_string();
    }
    info
}

fn assistant_info_with_usage(id: &str) -> agent_message::Info {
    let mut info = assistant_info(id);
    if let agent_message::Info::Assistant(assistant) = &mut info {
        assistant.time.created = 100;
        assistant.time.completed = Some(150);
        assistant.provider_id = "provider-a".to_string();
        assistant.model_id = "model-a".to_string();
        assistant.cost = 0.25;
        assistant.finish = Some("stop".to_string());
        assistant.tokens = agent_message::TokenInfo {
            total: Some(30),
            input: 11,
            output: 12,
            reasoning: 4,
            cache: agent_message::TokenCacheInfo { read: 2, write: 1 },
        };
    }
    info
}

fn part_base(part_id: &str, message_id: &str) -> agent_message::PartBase {
    agent_message::PartBase {
        id: part_id.to_string(),
        session_id: "session-1".to_string(),
        message_id: message_id.to_string(),
    }
}

fn text_message(info: agent_message::Info, text: &str) -> agent_message::WithParts {
    let message_id = info.id().to_string();
    agent_message::WithParts {
        info,
        parts: vec![agent_message::Part::Text(agent_message::TextPart {
            base: part_base(&format!("part-{message_id}"), &message_id),
            text: text.to_string(),
            synthetic: None,
            ignored: None,
            time: None,
            metadata: None,
        })],
    }
}

#[test]
fn session_messages_loaded_preserves_parent_order_after_completion_refresh() {
    let mut app = app();
    app.session_state.active_session_id = Some("session-1".to_string());
    let messages = vec![
        text_message(assistant_info_at_with_parent("assistant-1", "user-1", 1_000), "answer"),
        text_message(user_info_at("user-1", 9_000), "question"),
    ];

    let _ = super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionMessagesLoaded(Ok((
            "session-1".to_string(),
            messages,
            crate::app::models::TokenUsage::default(),
        ))),
    );

    assert_eq!(
        app.chat_view.chat.iter().map(|message| message.content.as_str()).collect::<Vec<_>>(),
        vec!["question", "answer"]
    );
    assert_eq!(
        app.chat_view.chat_message_ids,
        vec![Some("user-1".to_string()), Some("assistant-1".to_string())]
    );
}

#[test]
fn session_messages_loaded_same_content_preserves_scroll_and_ui_cache() {
    let mut app = app();
    app.session_state.active_session_id = Some("session-1".to_string());
    let messages = vec![
        text_message(assistant_info_with_usage("assistant-1"), "answer"),
        text_message(user_info_at("user-1", 900), "question"),
    ];
    let (live_chat, _) = loaded_chat_from_gateway_messages(messages.clone());
    app.chat_view.chat = live_chat;
    app.chat_view.chat_message_ids = vec![None; app.chat_view.chat.len()];
    app.chat_view.chat_virtualizer.sync_len(app.chat_view.chat.len(), 120.0);
    app.chat_view.chat_virtualizer.set_viewport_height(100.0);
    app.chat_view.chat_virtualizer.focus_turn_on_user(0);
    app.chat_view.active_session_view_state.base_ready = true;
    app.chat_view.active_session_view_state.updated_ms = 77;
    app.chat_view.active_session_view_state.calls.push(json!({ "id": "call-live" }));
    app.chat_view.active_session_view_state.message_meta_texts =
        vec![
            Some(crate::app::i18n::chat::MessageMeta::Model {
                model: "stale".to_string(),
                time_ms: None
            });
            app.chat_view.chat.len()
        ];
    app.chat_view.chat_render_cache.insert(0, Default::default());
    let previous_scroll_id = app.chat_view.chat_scroll_id.clone();
    let usage = crate::app::models::TokenUsage {
        input_tokens: 2,
        output_tokens: 3,
        cached_tokens: 4,
        reasoning_tokens: 5,
    };

    let task = super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionMessagesLoaded(Ok((
            "session-1".to_string(),
            messages,
            usage,
        ))),
    );

    assert!(task.is_some());
    assert_eq!(app.chat_view.chat_scroll_id, previous_scroll_id);
    assert_eq!(app.chat_view.chat_virtualizer.turn_focus_user_index(), Some(0));
    assert!(app.chat_view.active_session_view_state.base_ready);
    assert!(!app.chat_view.active_session_view_state.ui_preparing);
    assert_eq!(app.chat_view.active_session_view_state.updated_ms, 77);
    assert_eq!(app.chat_view.active_session_view_state.calls, vec![json!({ "id": "call-live" })]);
    assert!(app.chat_view.chat_render_cache.contains_key(&0));
    assert_eq!(
        app.chat_view.chat_message_ids,
        vec![Some("user-1".to_string()), Some("assistant-1".to_string())]
    );
    assert_eq!(app.chat_view.usage.input_tokens, 2);
    assert_eq!(app.chat_view.usage.output_tokens, 3);
    assert_eq!(app.chat_view.usage.cached_tokens, 4);
    assert_eq!(app.chat_view.usage.reasoning_tokens, 5);
    assert_eq!(app.chat_view.active_session_view_state.steps.len(), 1);
    assert_eq!(app.chat_view.active_session_view_state.steps[0].usage.input_tokens, 11);
    assert_eq!(app.chat_view.active_session_view_state.steps[0].usage.output_tokens, 12);
    assert_eq!(app.chat_view.active_session_view_state.steps[0].usage.cached_tokens, 3);
    assert_eq!(app.chat_view.active_session_view_state.steps[0].usage.reasoning_tokens, 4);
    assert_eq!(app.chat_view.active_session_view_state.message_meta_texts.len(), app.chat_view.chat.len());
    assert!(app.chat_view.active_session_view_state.message_meta_texts.iter().all(|meta| meta.as_ref().map(
        |meta| {
            meta.render(crate::app::i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese))
        }
    ) != Some(
        "stale".to_string()
    )));
}

#[test]
fn completed_session_refresh_keeps_scroll_when_the_reply_changes() {
    use crate::app::message::project::ProjectMessage;

    for turn_focused in [false, true] {
        let mut app = app();
        let session_id = "session-1".to_string();
        app.session_state.active_session_id = Some(session_id.clone());
        let open_generation = app.session_state.session_view_cache.begin_open(&session_id);
        app.get_session_runtime_mut(&session_id).stream_save.generation = 42;
        let messages = vec![
            text_message(user_info_at("user-1", 100), "question"),
            text_message(assistant_info_at_with_parent("assistant-1", "user-1", 200), "answer"),
            text_message(user_info_at("user-2", 300), "follow-up"),
            text_message(
                assistant_info_at_with_parent("assistant-2", "user-2", 400),
                "saved reply",
            ),
        ];
        let (saved_chat, saved_ids) = loaded_chat_from_gateway_messages(messages);
        let prepared = prepared_committed_history(&session_id, 0, saved_chat.clone(), saved_ids.clone());
        app.chat_view.chat = saved_chat;
        app.chat_view.chat_message_ids = saved_ids;
        app.chat_view.chat[3].content = "streamed reply".to_string();
        app.chat_view.active_session_view_state.base_ready = true;
        app.chat_view.chat_virtualizer.set_estimated_heights(&[90.0, 240.0, 70.0, 300.0]);
        app.chat_view.chat_virtualizer.set_viewport_height(180.0);
        if turn_focused {
            app.chat_view.chat_virtualizer.focus_turn_on_user(2);
        } else {
            app.chat_view.chat_virtualizer.set_scroll_top_px(145.0);
        }
        let scroll_id = app.chat_view.chat_scroll_id.clone();
        let scroll_top = app.chat_view.chat_virtualizer.scroll_top_px();

        let gateway_user_generation = app.session_state.gateway_user_generation;
        let task = super::lifecycle::handle(
            &mut app,
            ProjectMessage::SessionMessagesRefreshed {
                gateway_user_generation,
                open_generation,
                stream_generation: 42,
                result: Ok(prepared),
            },
        )
        .unwrap();

        assert!(task.units() > 0);
        assert_eq!(app.chat_view.chat[3].content, "saved reply");
        assert_eq!(app.chat_view.chat_scroll_id, scroll_id);
        assert_eq!(app.chat_view.chat_virtualizer.scroll_top_px(), scroll_top);
        assert_eq!(
            app.chat_view.chat_virtualizer.turn_focus_user_index(),
            turn_focused.then_some(2)
        );
        assert!(app.chat_view.active_session_view_state.base_ready);
        assert!(!app.chat_view.active_session_view_state.ui_preparing);
    }
}

fn prepared_committed_history(
    id: &str,
    first_seq: u64,
    messages: Vec<crate::app::models::ChatMessage>,
    ids: Vec<Option<String>>,
) -> crate::app::session::PreparedSessionOpen {
    let message_count = first_seq as usize + messages.len();
    let items = messages.into_iter().zip(ids).enumerate().map(|(index, (message, message_id))| {
        session_ui_types::SessionMessageRecord { seq_no: first_seq + index as u64, message_id, message }
    }).collect();
    crate::app::session::prepare_bounded_session_open(
        vw_api_session::GatewaySessionUiSummary {
            id: id.into(), title: String::new(), updated_ms: 500, message_count, call_count: 0,
            last_content: None, agent_binding: None, full_access: None,
        },
        vw_api_session::GatewaySessionMessagePage {
            items, next_cursor: None, previous_cursor: None, total_count: message_count,
        },
        false,
    )
}

#[test]
fn completed_session_refresh_cannot_replace_a_newer_turn() {
    use crate::app::message::project::ProjectMessage;

    let mut app = app();
    let session_id = "session-1".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    let open_generation = app.session_state.session_view_cache.begin_open(&session_id);
    app.get_session_runtime_mut(&session_id).stream_save.generation = 43;
    let messages = vec![
        text_message(user_info_at("user-1", 100), "question"),
        text_message(assistant_info_at("assistant-1", 200), "answer"),
    ];
    let (live_chat, live_ids) = loaded_chat_from_gateway_messages(messages);
    let prepared = prepared_committed_history(&session_id, 0, live_chat.clone(), live_ids.clone());
    app.chat_view.chat = live_chat;
    app.chat_view.chat_message_ids = live_ids;
    app.chat_view.chat[0].content = "newer turn".into();

    let gateway_user_generation = app.session_state.gateway_user_generation;
    let _ = super::lifecycle::handle(
        &mut app,
        ProjectMessage::SessionMessagesRefreshed {
            gateway_user_generation,
            open_generation,
            stream_generation: 42,
            result: Ok(prepared),
        },
    );

    assert_eq!(app.chat_view.chat[0].content, "newer turn");
}

#[test]
fn session_messages_loaded_changed_content_replaces_history_and_invalidates_ui_cache() {
    for (stale_role, stale_content) in
        [(ChatRole::Assistant, "stale answer"), (ChatRole::User, "answer")]
    {
        let mut app = app();
        app.session_state.active_session_id = Some("session-1".to_string());
        let messages = vec![
            text_message(assistant_info_at_with_parent("assistant-1", "user-1", 1_000), "answer"),
            text_message(user_info_at("user-1", 900), "question"),
        ];
        let (live_chat, _) = loaded_chat_from_gateway_messages(messages.clone());
        app.chat_view.chat = live_chat;
        app.chat_view.chat[1].role = stale_role;
        app.chat_view.chat[1].content = stale_content.to_string();
        app.chat_view.chat_message_ids = vec![None; app.chat_view.chat.len()];
        app.chat_view.active_session_view_state.base_ready = true;
        app.chat_view.chat_render_cache.insert(0, Default::default());
        let previous_scroll_id = app.chat_view.chat_scroll_id.clone();

        let task = super::lifecycle::handle(
            &mut app,
            crate::app::message::project::ProjectMessage::SessionMessagesLoaded(Ok((
                "session-1".to_string(),
                messages,
                crate::app::models::TokenUsage::default(),
            ))),
        );

        assert!(task.is_some());
        assert_ne!(app.chat_view.chat_scroll_id, previous_scroll_id);
        assert_eq!(app.chat_view.chat[1].role, ChatRole::Assistant);
        assert_eq!(app.chat_view.chat[1].content, "answer");
        assert!(app.chat_view.chat_render_cache.is_empty());
        assert!(!app.chat_view.active_session_view_state.base_ready);
        assert!(app.chat_view.active_session_view_state.ui_preparing);
        assert_eq!(
            app.chat_view.chat_message_ids,
            vec![Some("user-1".to_string()), Some("assistant-1".to_string())]
        );
    }
}

#[test]
fn session_created_inserts_unique_session_and_resets_active_chat_state() {
    let mut app = app();
    let info = session_info("s1", "First", "/tmp/project");
    app.workspace_state.new_session_creating = true;
    app.navigation_tabs.project_path = Some("/tmp/project".to_string());
    app.session_state.sessions = vec![info.clone()];
    app.chat_view.chat.push(crate::app::models::ChatMessage {
        role: ChatRole::User,
        content: "old".to_string(),
        model: None,
        think_timing: Vec::new(),
        processing_timing: None,
    });
    app.chat_view.chat_message_ids = vec![Some("old".to_string())];

    let task = super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionCreated(info.clone()),
    );

    assert!(task.is_some());
    assert_eq!(app.workspace_state.new_session_last_directory.as_deref(), Some("/tmp/project"));
    assert_eq!(app.session_state.sessions.iter().filter(|s| s.id == "s1").count(), 1);
    assert_eq!(app.workspace_state.project_sessions.get("/tmp/project").unwrap()[0].id, "s1");
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("s1"));
    assert!(app.chat_view.chat.is_empty());
    assert!(app.chat_view.chat_message_ids.is_empty());
    assert_eq!(app.chat_view.usage, crate::app::models::TokenUsage::default());
    assert!(!app.workspace_state.new_session_creating);
}

#[test]
fn session_created_without_project_path_uses_session_directory_bucket() {
    let mut app = app();
    let info = session_info("s-dir", "Directory Session", "/tmp/session-dir");

    let task = super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionCreated(info),
    );

    assert!(task.is_some());
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("s-dir"));
    assert_eq!(
        app.workspace_state.project_sessions.get("/tmp/session-dir").expect("directory bucket")[0].id,
        "s-dir"
    );
}

#[test]
fn discovered_child_session_does_not_replace_active_parent() {
    let mut app = app();
    let parent = session_info("parent", "Parent", "/tmp/project");
    let mut child = session_info("child", "Child", "/tmp/project");
    child.parent_id = Some(parent.id.clone());
    app.navigation_tabs.project_path = Some("/tmp/project".to_string());
    app.session_state.active_session_id = Some(parent.id.clone());
    app.session_state.sessions = vec![parent];
    app.chat_view.chat.push(crate::app::models::ChatMessage {
        role: ChatRole::User,
        content: "parent chat".to_string(),
        model: None,
        think_timing: Vec::new(),
        processing_timing: None,
    });
    app.chat_view.chat_message_ids = vec![Some("parent-message".to_string())];

    let task = super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionCreated(child),
    );

    assert!(task.is_some());
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("parent"));
    assert_eq!(app.chat_view.chat[0].content, "parent chat");
    assert_eq!(app.chat_view.chat_message_ids, vec![Some("parent-message".to_string())]);
    assert!(app.session_state.sessions.iter().any(|session| session.id == "child"));
    assert!(
        app.workspace_state.project_sessions
            .get("/tmp/project")
            .expect("project session bucket")
            .iter()
            .any(|session| session.id == "child")
    );
}

#[test]
fn session_messages_loaded_keeps_reset_local_history_when_gateway_returns_stale_tail() {
    let mut app = app();
    app.session_state.active_session_id = Some("session-1".to_string());
    app.session_state.sessions = vec![session_info("session-1", "First", "/tmp/project")];
    app.chat_view.chat = vec![
        crate::app::models::ChatMessage {
            role: ChatRole::User,
            content: "keep".to_string(),
            model: None,
            think_timing: Vec::new(),
            processing_timing: None,
        },
        crate::app::models::ChatMessage {
            role: ChatRole::User,
            content: "new question".to_string(),
            model: None,
            think_timing: Vec::new(),
            processing_timing: None,
        },
        crate::app::models::ChatMessage {
            role: ChatRole::Assistant,
            content: "new answer".to_string(),
            model: None,
            think_timing: Vec::new(),
            processing_timing: None,
        },
    ];
    app.chat_view.chat_message_ids = vec![
        Some("user-keep".to_string()),
        Some("user-new".to_string()),
        Some("assistant-new".to_string()),
    ];
    app.store_session_chat_snapshot(
        "session-1".to_string(),
        crate::app::session::shared_chat_messages(app.chat_view.chat.clone()),
        app.chat_view.chat_message_ids.clone(),
    );
    app.mark_session_history_reset_boundary(
        "session-1".to_string(),
        vec![Some("user-keep".to_string())],
    );

    let stale_messages = vec![
        text_message(user_info("user-keep"), "keep"),
        text_message(assistant_info("assistant-old"), "old answer"),
        text_message(user_info("user-old"), "old follow-up"),
        text_message(user_info("user-new"), "new question"),
        text_message(assistant_info("assistant-new"), "new answer"),
    ];

    let _ = super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionMessagesLoaded(Ok((
            "session-1".to_string(),
            stale_messages,
            crate::app::models::TokenUsage::default(),
        ))),
    );

    let contents = app.chat_view.chat.iter().map(|message| message.content.as_str()).collect::<Vec<_>>();
    assert_eq!(contents, vec!["keep", "new question", "new answer"]);
    assert_eq!(
        app.chat_view.chat_message_ids,
        vec![
            Some("user-keep".to_string()),
            Some("user-new".to_string()),
            Some("assistant-new".to_string()),
        ]
    );
}





#[test]
fn session_archive_active_without_replacement_clears_active_view() {
    let mut app = app();
    let info = session_info("s1", "First", "/tmp/project");
    app.session_state.sessions = vec![info.clone()];
    app.workspace_state.project_sessions.insert("/tmp/project".to_string(), vec![info]);
    app.session_state.active_session_id = Some("s1".to_string());
    app.chat_view.chat.push(crate::app::models::ChatMessage {
        role: ChatRole::User,
        content: "old".to_string(),
        model: None,
        think_timing: Vec::new(),
        processing_timing: None,
    });

    let task = super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionArchivePressed("s1".to_string()),
    );

    assert!(task.is_some());
    assert!(app.session_state.sessions[0].time.archived.is_some());
    assert!(app.workspace_state.project_sessions.get("/tmp/project").unwrap()[0].time.archived.is_some());
    assert!(app.session_state.active_session_id.is_none());
    assert!(app.chat_view.chat.is_empty());
    assert_eq!(app.chat_view.usage, crate::app::models::TokenUsage::default());
    assert!(app.chat_view.active_session_view_state.steps.is_empty());
    assert!(app.chat_view.active_session_view_state.calls.is_empty());
    assert!(!app.chat_view.active_session_view_state.ui_preparing);
    assert!(!app.chat_view.active_session_view_state.base_ready);
}

#[test]
fn session_archive_active_switches_to_next_unarchived_session() {
    let mut app = app();
    let active = session_info("active", "Active", "/tmp/project");
    let mut archived = session_info("archived", "Archived", "/tmp/project");
    archived.time.archived = Some(2);
    let next = session_info("next", "Next", "/tmp/project");
    app.session_state.sessions = vec![active, archived, next];
    app.session_state.active_session_id = Some("active".to_string());

    let task = super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionArchivePressed("active".to_string()),
    );

    assert!(task.is_some());
    assert!(app.session_state.sessions[0].time.archived.is_some());
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("next"));
}

#[test]
fn session_delete_active_switches_to_remaining_unarchived_session() {
    let mut app = app();
    let deleted = session_info("deleted", "Deleted", "/tmp/project");
    let next = session_info("next", "Next", "/tmp/project");
    app.session_state.sessions = vec![deleted.clone(), next.clone()];
    app.workspace_state.project_sessions.insert("/tmp/project".to_string(), vec![deleted, next]);
    app.session_state.active_session_id = Some("deleted".to_string());

    let task = super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionDeletePressed("deleted".to_string()),
    );

    assert!(task.is_some());
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("next"));
    assert_eq!(
        app.session_state.sessions.iter().map(|session| session.id.as_str()).collect::<Vec<_>>(),
        vec!["next"]
    );
    assert_eq!(
        app.workspace_state.project_sessions
            .get("/tmp/project")
            .unwrap()
            .iter()
            .map(|session| session.id.as_str())
            .collect::<Vec<_>>(),
        vec!["next"]
    );
}

#[test]
fn session_delete_active_without_replacement_clears_chat_usage_and_runtime_state() {
    let mut app = app();
    let deleted = session_info("deleted", "Deleted", "/tmp/project");
    app.session_state.sessions = vec![deleted.clone()];
    app.workspace_state.project_sessions.insert("/tmp/project".to_string(), vec![deleted]);
    app.session_state.active_session_id = Some("deleted".to_string());
    app.chat_view.chat.push(crate::app::models::ChatMessage {
        role: ChatRole::Assistant,
        content: "old answer".to_string(),
        model: None,
        think_timing: Vec::new(),
        processing_timing: None,
    });
    app.chat_view.usage.output_tokens = 42;
    app.chat_view.active_session_view_state.updated_ms = 99;

    let task = super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionDeletePressed("deleted".to_string()),
    );

    assert!(task.is_some());
    assert!(app.session_state.sessions.is_empty());
    assert!(app.workspace_state.project_sessions.get("/tmp/project").unwrap().is_empty());
    assert!(app.session_state.active_session_id.is_none());
    assert!(app.chat_view.chat.is_empty());
    assert_eq!(app.chat_view.usage, crate::app::models::TokenUsage::default());
    assert!(app.chat_view.active_session_view_state.steps.is_empty());
    assert!(app.chat_view.active_session_view_state.calls.is_empty());
    assert!(!app.chat_view.active_session_view_state.ui_preparing);
    assert!(!app.chat_view.active_session_view_state.base_ready);
}

#[test]
fn session_messages_loaded_empty_history_marks_base_ready_without_ui_task() {
    let mut app = app();
    app.session_state.active_session_id = Some("session-1".to_string());
    let usage = crate::app::models::TokenUsage {
        input_tokens: 2,
        output_tokens: 3,
        cached_tokens: 4,
        reasoning_tokens: 5,
    };

    let task = super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionMessagesLoaded(Ok((
            "session-1".to_string(),
            Vec::new(),
            usage,
        ))),
    );

    assert!(task.is_some());
    assert!(app.chat_view.chat.is_empty());
    assert!(app.chat_view.chat_message_ids.is_empty());
    assert_eq!(app.chat_view.usage.input_tokens, 2);
    assert_eq!(app.chat_view.usage.output_tokens, 3);
    assert_eq!(app.chat_view.usage.cached_tokens, 4);
    assert_eq!(app.chat_view.usage.reasoning_tokens, 5);
    assert!(app.chat_view.active_session_view_state.base_ready);
    assert!(!app.chat_view.active_session_view_state.ui_preparing);
}

#[test]
fn session_messages_loaded_restores_the_historical_session_model() {
    let mut app = app();
    let previous_scroll_id = app.chat_view.chat_scroll_id.clone();
    app.session_state.model = "provider/current-model".to_string();
    app.session_state.auto_model = false;
    app.prepare_historical_session_model("session-1");
    app.session_state.active_session_id = Some("session-1".to_string());
    app.sync_active_session_preferences();

    let task = super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionMessagesLoaded(Ok((
            "session-1".to_string(),
            vec![text_message(assistant_info_with_usage("assistant-history"), "answer")],
            crate::app::models::TokenUsage::default(),
        ))),
    );

    assert!(task.is_some());
    assert_eq!(app.session_state.model, "provider/current-model");
    assert!(!app.session_state.auto_model);
    assert_eq!(app.get_session_runtime("session-1").model, "provider-a/model-a");
    assert_ne!(app.chat_view.chat_scroll_id, previous_scroll_id);
}

#[test]
fn session_messages_loaded_restores_model_without_usage_or_step_parts() {
    let mut app = app();
    app.session_state.model = "provider/global-model".to_string();
    app.session_state.auto_model = false;
    app.prepare_historical_session_model("session-1");
    app.session_state.active_session_id = Some("session-1".to_string());

    let task = super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionMessagesLoaded(Ok((
            "session-1".to_string(),
            vec![text_message(assistant_info("assistant-history"), "answer")],
            crate::app::models::TokenUsage::default(),
        ))),
    );

    assert!(task.is_some());
    assert_eq!(app.session_state.model, "provider/global-model");
    assert!(!app.session_state.auto_model);
    assert_eq!(app.get_session_runtime("session-1").model, "provider-a/model-a");
}

#[test]
fn session_messages_loaded_empty_gateway_history_restores_cached_chat() {
    let mut app = app();
    app.session_state.active_session_id = Some("session-1".to_string());
    let cached = vec![crate::app::models::ChatMessage {
        role: ChatRole::User,
        content: "cached question".to_string(),
        model: None,
        think_timing: Vec::new(),
        processing_timing: None,
    }];
    app.store_session_chat_snapshot(
        "session-1".to_string(),
        crate::app::session::shared_chat_messages(cached),
        vec![Some("cached-user".to_string())],
    );

    let task = super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionMessagesLoaded(Ok((
            "session-1".to_string(),
            Vec::new(),
            crate::app::models::TokenUsage::default(),
        ))),
    );

    assert!(task.is_some());
    assert_eq!(app.chat_view.chat.len(), 1);
    assert_eq!(app.chat_view.chat[0].content, "cached question");
    assert_eq!(app.chat_view.chat_message_ids, vec![Some("cached-user".to_string())]);
    assert!(app.chat_view.active_session_view_state.ui_preparing);
    assert!(!app.chat_view.active_session_view_state.base_ready);
}

#[test]
fn session_messages_loaded_shorter_gateway_history_preserves_cached_chat() {
    let mut app = app();
    let session_id = "session-shorter-gateway-history";
    app.session_state.active_session_id = Some(session_id.to_string());
    let cached = vec![
        crate::app::models::ChatMessage {
            role: ChatRole::User,
            content: "original question".to_string(),
            model: None,
            think_timing: Vec::new(),
            processing_timing: None,
        },
        crate::app::models::ChatMessage {
            role: ChatRole::Assistant,
            content: "original answer".to_string(),
            model: Some("provider-a/model-a".to_string()),
            think_timing: Vec::new(),
            processing_timing: None,
        },
        crate::app::models::ChatMessage {
            role: ChatRole::User,
            content: "latest question".to_string(),
            model: None,
            think_timing: Vec::new(),
            processing_timing: None,
        },
    ];
    app.store_session_chat_snapshot(
        session_id.to_string(),
        crate::app::session::shared_chat_messages(cached),
        vec![
            Some("original-user".to_string()),
            Some("original-assistant".to_string()),
            Some("latest-user".to_string()),
        ],
    );

    let task = super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionMessagesLoaded(Ok((
            session_id.to_string(),
            vec![text_message(user_info("latest-user"), "latest question")],
            crate::app::models::TokenUsage::default(),
        ))),
    );

    assert!(task.is_some());
    assert_eq!(app.chat_view.chat.len(), 3);
    assert_eq!(app.chat_view.chat[0].content, "original question");
    assert_eq!(app.chat_view.chat[1].content, "original answer");
    assert_eq!(app.chat_view.chat[2].content, "latest question");
    assert_eq!(
        app.chat_view.chat_message_ids,
        vec![
            Some("original-user".to_string()),
            Some("original-assistant".to_string()),
            Some("latest-user".to_string()),
        ]
    );
}

#[test]
fn session_messages_loaded_error_without_cached_history_sets_error_message() {
    let mut app = app();
    app.session_state.active_session_id = Some("session-1".to_string());

    let task = super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionMessagesLoaded(Err(
            "gateway unavailable".to_string(),
        )),
    );

    assert!(task.is_some());
    assert_eq!(
        app.input_feedback.error_message.as_deref(),
        Some("Failed to load session messages: gateway unavailable")
    );
}

#[test]
fn session_messages_loaded_error_restores_cached_history_when_available() {
    let mut app = app();
    app.session_state.active_session_id = Some("session-1".to_string());
    let cached = vec![crate::app::models::ChatMessage {
        role: ChatRole::Assistant,
        content: "cached answer".to_string(),
        model: None,
        think_timing: Vec::new(),
        processing_timing: None,
    }];
    app.store_session_chat_snapshot(
        "session-1".to_string(),
        crate::app::session::shared_chat_messages(cached),
        Vec::new(),
    );

    let task = super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionMessagesLoaded(Err(
            "gateway unavailable".to_string(),
        )),
    );

    assert!(task.is_some());
    assert!(app.input_feedback.error_message.is_none());
    assert_eq!(app.chat_view.chat.len(), 1);
    assert_eq!(app.chat_view.chat[0].content, "cached answer");
    assert_eq!(app.chat_view.chat_message_ids, vec![None]);
    assert!(app.chat_view.active_session_view_state.ui_preparing);
    assert!(!app.chat_view.active_session_view_state.base_ready);
}

#[test]
fn session_messages_loaded_for_inactive_session_preserves_active_state() {
    let mut app = app();
    app.session_state.active_session_id = Some("active".to_string());
    app.chat_view.chat.push(crate::app::models::ChatMessage {
        role: ChatRole::User,
        content: "keep".to_string(),
        model: None,
        think_timing: Vec::new(),
        processing_timing: None,
    });
    app.chat_view.usage.input_tokens = 7;

    let task = super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionMessagesLoaded(Ok((
            "inactive".to_string(),
            vec![text_message(user_info("inactive-message"), "discard")],
            crate::app::models::TokenUsage::default(),
        ))),
    );

    assert!(task.is_some());
    assert_eq!(app.chat_view.chat.len(), 1);
    assert_eq!(app.chat_view.chat[0].content, "keep");
    assert_eq!(app.chat_view.usage.input_tokens, 7);
}

#[test]
fn prepared_session_open_for_inactive_target_preserves_active_state() {
    let mut app = app();
    app.session_state.active_session_id = Some("active".to_string());
    app.chat_view.chat.push(crate::app::models::ChatMessage {
        role: ChatRole::User,
        content: "keep".to_string(),
        model: None,
        think_timing: Vec::new(),
        processing_timing: None,
    });
    let prepared = crate::app::session::prepare_session_open(
        "inactive".to_string(),
        vec![crate::app::models::ChatMessage {
            role: ChatRole::Assistant,
            content: "discard".to_string(),
            model: None,
            think_timing: Vec::new(),
            processing_timing: None,
        }],
        vec![Some("inactive-message".to_string())],
        crate::app::models::TokenUsage::default(),
        Vec::new(),
        Vec::new(),
        0,
        None,
        false,
    );

    let task = super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionOpenPrepared {
            target_session_id: "inactive".to_string(),
            project_path: "/tmp/project".to_string(),
            open_generation: 0,
            source: crate::app::message::project::PreparedSessionOpenSource::RemoteHistory,
            result: Ok(prepared),
        },
    );

    assert!(task.is_some());
    assert_eq!(app.chat_view.chat.len(), 1);
    assert_eq!(app.chat_view.chat[0].content, "keep");
}

#[test]
fn loaded_session_preserves_step_llm_raw_for_active_view() {
    let mut app = app();
    app.session_state.active_session_id = Some("session-1".to_string());
    let mut prepared = crate::app::session::prepare_session_open(
        "session-1".to_string(),
        Vec::new(),
        Vec::new(),
        crate::app::models::TokenUsage::default(),
        Vec::new(),
        Vec::new(),
        0,
        None,
        false,
    );
    let raw_key = ("session-1".to_string(), "turn-3".to_string(), 3);
    let other_key = ("session-1".to_string(), "turn-8".to_string(), 8);
    prepared.step_llm_raw = std::collections::HashMap::from([(
        raw_key.clone(),
        json!({"output": {"reasoning_content": "kept"}}),
    )]);
    prepared.llm_raw_step_indices = vec![raw_key.clone(), other_key.clone()];

    let task = super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionOpenPrepared {
            target_session_id: "session-1".to_string(),
            project_path: "/tmp/project".to_string(),
            open_generation: 0,
            source: crate::app::message::project::PreparedSessionOpenSource::RemoteHistory,
            result: Ok(prepared),
        },
    );

    assert!(task.is_some());
    assert_eq!(
        app.chat_view.active_session_view_state.step_llm_raw[&raw_key]["output"]["reasoning_content"],
        "kept"
    );
    assert_eq!(
        app.chat_view.active_session_view_state.llm_raw_step_indices,
        std::collections::HashSet::from([raw_key, other_key])
    );
}

#[test]
fn loaded_session_refreshes_raw_when_trajectory_is_already_open() {
    let mut app = app();
    app.session_state.active_session_id = Some("session-1".to_string());
    app.chat_view.chat_panel_mode = crate::app::state::ChatPanelMode::Trajectory;
    let mut prepared = crate::app::session::prepare_session_open(
        "session-1".to_string(),
        Vec::new(),
        Vec::new(),
        crate::app::models::TokenUsage::default(),
        Vec::new(),
        Vec::new(),
        0,
        None,
        false,
    );
    prepared.llm_raw_step_indices = vec![
        ("session-1".to_string(), "turn-3".to_string(), 3),
        ("session-1".to_string(), "turn-8".to_string(), 8),
    ];

    let task = super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionOpenPrepared {
            target_session_id: "session-1".to_string(),
            project_path: "/tmp/project".to_string(),
            open_generation: 0,
            source: crate::app::message::project::PreparedSessionOpenSource::RemoteHistory,
            result: Ok(prepared),
        },
    )
    .expect("prepared session should be handled");

    assert_eq!(task.units(), 2);
    assert!(app.chat_interaction.trajectory_raw_loading.contains(&(
        "session-1".to_string(),
        "turn-3".to_string(),
        3,
    )));
    assert!(app.chat_interaction.trajectory_raw_loading.contains(&(
        "session-1".to_string(),
        "turn-8".to_string(),
        8,
    )));
}

#[test]
fn session_reopen_restores_gateway_identity_and_full_access() {
    let (mut app, _) = crate::app::App::new();
    app.session_state.last_llm_full_access = Some(false);
    let mut prepared = crate::app::session::prepare_session_open(
        "unified-reopen".into(),
        vec![],
        vec![],
        Default::default(),
        vec![],
        vec![],
        0,
        None,
        false,
    );
    prepared.agent_binding = Some(vw_api_chat_identity::SessionAgentIdentity {
        agent: "acp-codex".into(),
        label: Some("固化助手名称".into()),
        acp_agent: Some("codex".into()),
    });
    prepared.full_access = Some(true);
    app.session_state.active_session_id = Some("unified-reopen".into());
    let _ = super::lifecycle::handle(
        &mut app,
        crate::app::message::project::ProjectMessage::SessionOpenPrepared {
            target_session_id: "unified-reopen".into(),
            project_path: "/tmp/project".into(),
            open_generation: 0,
            source: crate::app::message::project::PreparedSessionOpenSource::RemoteHistory,
            result: Ok(prepared),
        },
    );
    let runtime = app.get_session_runtime("unified-reopen");
    assert_eq!(runtime.agent.as_deref(), Some("acp-codex"));
    assert_eq!(runtime.acp_agent.as_deref(), Some("codex"));
    assert_eq!(runtime.agent_label.as_deref(), Some("固化助手名称"));
    assert!(runtime.full_access_enabled);
    assert_eq!(app.session_state.last_llm_full_access, Some(false));
}

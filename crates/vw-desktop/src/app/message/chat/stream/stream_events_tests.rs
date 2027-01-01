#[test]
fn stream_events_tests_module_is_wired() {
    assert!(module_path!().ends_with("stream_events_tests"));
}

use crate::app::components::chat_panel::virtualizer::{ChatScrollMode, ChatVirtualizer};
use crate::app::models::{ChatMessage, ChatRole};
use crate::app::state::{
    AcpHistoryReplayMode, AgentRequest, ChatSendBehavior, QuickMessageHandoffState,
};
use crate::app::{Message, QueueItem};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

fn message(role: ChatRole, content: &str) -> ChatMessage {
    ChatMessage {
        role,
        content: content.to_string(),
        model: None,
        think_timing: Vec::new(),
        processing_timing: None,
    }
}

async fn collect_task_messages(task: iced::Task<Message>) -> Vec<Message> {
    use iced_runtime::futures::futures::StreamExt;

    let Some(mut stream) = iced_runtime::task::into_stream(task.collect()) else {
        return Vec::new();
    };
    while let Some(action) = stream.next().await {
        if let iced_runtime::Action::Output(messages) = action {
            return messages;
        }
    }
    Vec::new()
}

fn queue_item(send_behavior: ChatSendBehavior) -> QueueItem {
    QueueItem {
        collaboration: None,
        knowledge: None,
        media_model: None,
        created_ms: 1,
        query: "query".to_string(),
        attachments: Vec::new(),
        root: None,
        model: None,
        reasoning_effort: None,
        acp_test: false,
        acp_model_source: Default::default(),
        acp_agent: None,
        acp_allowed_tools: None,
        agent: None,
        allowed_tools: None,
        require_agent_tool: false,
        acp_native_selection: None,
        acp_force_new_session: false,
        acp_history_mode: AcpHistoryReplayMode::Discard,
        acp_recent_count: 0,
        full_access_enabled: false,
        send_behavior,
        request_history_override: None,
        resume_history_only: false,
        workflow_mode_enabled: false,
        goal_mode_enabled: false,
    }
}

fn agent_request(id: u64, session_id: &str) -> Arc<AgentRequest> {
    Arc::new(AgentRequest {
        collaboration: None,
        knowledge: None,
        media_model: None,
        id,
        session: session_id.to_string(),
        query: "query".to_string(),
        root: None,
        model: None,
        reasoning_effort: None,
        acp_test: false,
        acp_model_source: Default::default(),
        acp_agent: None,
        acp_allowed_tools: None,
        agent: None,
        allowed_tools: None,
        require_agent_tool: false,
        acp_native_selection: None,
        acp_force_new_session: false,
        acp_history_mode: AcpHistoryReplayMode::Discard,
        acp_recent_count: 0,
        full_access_enabled: Some(false),
        resume_history_only: false,
        workflow_mode_enabled: false,
        goal_mode_enabled: false,
        history: Vec::new(),
    })
}

fn workflow_parent_request(id: u64, session_id: &str) -> Arc<AgentRequest> {
    let mut request = agent_request(id, session_id);
    Arc::get_mut(&mut request).unwrap().workflow_mode_enabled = true;
    request
}

#[test]
fn background_stream_mutation_invalidates_cached_session_view() {
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("background".to_string());
    app.chat_view.chat = vec![message(ChatRole::Assistant, "cached response")];
    app.stash_active_session_view();
    assert!(app.session_state.session_view_cache.contains("background"));

    app.session_state.active_session_id = Some("foreground".to_string());
    let _ = super::handle_agent_session_delta(
        &mut app,
        "background".to_string(),
        " updated".to_string(),
    );

    assert!(!app.session_state.session_view_cache.contains("background"));
}

#[test]
fn background_stream_reuses_exclusive_history_and_preserves_snapshot_readers() {
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("foreground".into());
    let id = "background";
    app.store_session_chat_snapshot(
        id.into(),
        Arc::from(vec![message(ChatRole::User, "question"), message(ChatRole::Assistant, "text")]),
        vec![Some("user".into()), Some("assistant".into())],
    );
    let history = app.session_state.session_chat_cache[id].as_ptr();
    let ids = app.session_state.session_chat_message_id_cache[id].as_ptr();
    let _ = super::handle_agent_session_delta(&mut app, id.into(), "tool shell\n{}\n".into());
    let reader = app.cached_chat_messages(id).unwrap();
    assert_eq!(reader.as_ptr(), history);
    assert_eq!(app.session_state.session_chat_message_id_cache[id].as_ptr(), ids);
    assert_eq!(reader[1].content, "text\ntool shell\n{}\n");

    let _ = super::handle_agent_session_delta(&mut app, id.into(), "done".into());
    let latest = app.cached_chat_messages(id).unwrap();
    assert!(!Arc::ptr_eq(&reader, &latest));
    assert_eq!(reader[1].content, "text\ntool shell\n{}\n");
    assert_eq!(latest[0].content, "question");
    assert_eq!(latest[1].content, "text\ntool shell\n{}\ndone");
    assert_eq!(
        app.session_state.session_chat_message_id_cache[id][1].as_deref(),
        Some("assistant")
    );
}

#[test]
fn running_session_switch_preserves_history_after_background_delta() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "running-session".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat = vec![
        message(ChatRole::User, "old question"),
        message(ChatRole::Assistant, "old answer"),
        message(ChatRole::User, "current question"),
        message(ChatRole::Assistant, "current"),
    ];
    app.chat_view.chat_message_ids = vec![
        Some("old-user-id".to_string()),
        Some("old-assistant-id".to_string()),
        Some("current-user-id".to_string()),
        None,
    ];
    let runtime = app.get_session_runtime_mut(&session_id);
    runtime.request_lifecycle.is_requesting = true;
    runtime.request_lifecycle.active_agent_request = Some(agent_request(42, &session_id));

    let _ = super::handle_agent_session_delta(&mut app, session_id.clone(), " partial".to_string());
    assert!(app.cached_chat_messages(&session_id).is_none());

    app.stash_active_session_view();
    app.session_state.active_session_id = Some("foreground-session".to_string());
    app.chat_view.chat = vec![message(ChatRole::User, "foreground")];
    app.chat_view.chat_message_ids = vec![Some("foreground-id".to_string())];
    let _ =
        super::handle_agent_session_delta(&mut app, session_id.clone(), " complete".to_string());

    app.session_state.active_session_id = Some(session_id.clone());
    app.restore_chat_for_session(&session_id);

    assert_eq!(
        app.chat_view.chat.iter().map(|entry| entry.content.as_str()).collect::<Vec<_>>(),
        vec!["old question", "old answer", "current question", "current partial complete"]
    );
    assert_eq!(
        app.chat_view.chat_message_ids,
        vec![
            Some("old-user-id".to_string()),
            Some("old-assistant-id".to_string()),
            Some("current-user-id".to_string()),
            None,
        ]
    );
}

#[test]
fn running_session_cross_project_switch_preserves_history_after_background_delta() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "running-session".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat = vec![
        message(ChatRole::User, "old question"),
        message(ChatRole::Assistant, "old answer"),
        message(ChatRole::User, "current question"),
        message(ChatRole::Assistant, "current"),
    ];
    app.chat_view.chat_message_ids = vec![
        Some("old-user-id".to_string()),
        Some("old-assistant-id".to_string()),
        Some("current-user-id".to_string()),
        None,
    ];
    let runtime = app.get_session_runtime_mut(&session_id);
    runtime.request_lifecycle.is_requesting = true;
    runtime.request_lifecycle.active_agent_request = Some(agent_request(42, &session_id));

    let _ = super::handle_agent_session_delta(&mut app, session_id.clone(), " partial".to_string());
    assert!(app.cached_chat_messages(&session_id).is_none());

    app.stash_active_session_view();
    let _ = app.open_project("/workspace/other-project".to_string());
    app.session_state.active_session_id = Some("foreground-session".to_string());
    app.chat_view.chat = vec![message(ChatRole::User, "foreground")];
    app.chat_view.chat_message_ids = vec![Some("foreground-id".to_string())];
    let _ =
        super::handle_agent_session_delta(&mut app, session_id.clone(), " complete".to_string());

    app.session_state.active_session_id = Some(session_id.clone());
    app.restore_chat_for_session(&session_id);

    assert_eq!(
        app.chat_view.chat.iter().map(|entry| entry.content.as_str()).collect::<Vec<_>>(),
        vec!["old question", "old answer", "current question", "current partial complete"]
    );
    assert_eq!(
        app.chat_view.chat_message_ids,
        vec![
            Some("old-user-id".to_string()),
            Some("old-assistant-id".to_string()),
            Some("current-user-id".to_string()),
            None,
        ]
    );
}

#[test]
fn running_first_response_reopens_from_refreshed_sidebar_without_resending() {
    use crate::app::message::project::{self, ProjectMessage};

    let (mut app, _) = crate::app::App::new();
    let id = "running-first-response";
    let project_path = "/workspace/project";
    let directory = "/workspace/project-worktree";
    app.navigation_tabs.project_path = Some(project_path.into());
    app.session_state.active_session_id = Some(id.into());
    app.chat_view.chat = vec![message(ChatRole::User, "question")];
    app.chat_view.chat_message_ids = vec![Some("user-id".into())];
    let request = agent_request(42, id);
    let runtime = app.get_session_runtime_mut(id);
    runtime.draft = Some(crate::app::state::SessionDraft {
        collaboration: Default::default(),
        project_path: project_path.into(),
        directory: directory.into(),
        history_len: 0,
    });
    runtime.request_lifecycle.is_requesting = true;
    runtime.request_lifecycle.active_agent_request = Some(request.clone());

    let _ = app.open_project("/workspace/other-project".into());
    let _ = super::handle_agent_stream_delta(&mut app, 42, "partial answer".into());
    let mut pending = session_info(id, directory, None);
    pending.mark_first_response_pending();
    let generation = app.session_state.gateway_user_generation;
    let _ = project::update(
        &mut app,
        ProjectMessage::ProjectSessionsLoaded(generation, project_path.into(), Ok(vec![pending])),
    );
    let _ = project::update(
        &mut app,
        ProjectMessage::OpenProjectSessionPressed(directory.into(), id.into()),
    );

    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some(project_path));
    assert_eq!(app.session_state.active_session_id.as_deref(), Some(id));
    assert!(app.session_is_requesting(id));
    let active_request = app.session_state.session_runtime_states[id]
        .request_lifecycle
        .active_agent_request
        .as_ref();
    assert!(active_request.is_some_and(|active| Arc::ptr_eq(active, &request)));
    assert_eq!(app.chat_view.chat.len(), 2);
    assert_eq!(app.chat_view.chat[1].content, "partial answer");
    assert_eq!(app.chat_view.chat_message_ids, vec![Some("user-id".into()), None]);
}

#[test]
fn running_session_switch_preserves_history_on_terminal_without_delta() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "running-session".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat = vec![
        message(ChatRole::User, "old question"),
        message(ChatRole::Assistant, "old answer"),
        message(ChatRole::User, "current question"),
        message(ChatRole::Assistant, "current"),
    ];
    app.chat_view.chat_message_ids =
        vec![Some("old-user-id".to_string()), Some("old-assistant-id".to_string()), None, None];
    let runtime = app.get_session_runtime_mut(&session_id);
    runtime.request_lifecycle.is_requesting = true;
    runtime.request_lifecycle.active_agent_request = Some(agent_request(42, &session_id));

    let _ = super::handle_agent_session_delta(&mut app, session_id.clone(), " partial".to_string());
    assert!(app.cached_chat_messages(&session_id).is_none());

    app.stash_active_session_view();
    app.session_state.active_session_id = Some("foreground-session".to_string());
    app.chat_view.chat = vec![message(ChatRole::User, "foreground")];
    app.chat_view.chat_message_ids = vec![Some("foreground-id".to_string())];
    let _ = super::handle_agent_stream_done(
        &mut app,
        42,
        crate::app::models::TokenUsage::default(),
        Some("current-assistant-id".to_string()),
        Some("current-user-id".to_string()),
    );

    app.session_state.active_session_id = Some(session_id.clone());
    app.restore_chat_for_session(&session_id);

    assert_eq!(
        app.chat_view.chat.iter().map(|entry| entry.content.as_str()).collect::<Vec<_>>(),
        vec!["old question", "old answer", "current question", "current partial"]
    );
    assert_eq!(
        app.chat_view.chat_message_ids,
        vec![
            Some("old-user-id".to_string()),
            Some("old-assistant-id".to_string()),
            Some("current-user-id".to_string()),
            Some("current-assistant-id".to_string()),
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn generated_git_commit_message_fills_form_then_dispatches_commit_action() {
    let (mut app, _) = crate::app::App::new();
    app.navigation_tabs.project_path = Some("/workspace/project".to_string());
    app.session_state.quick_message_handoff =
        Some(QuickMessageHandoffState::WaitingForGitCommitMessage {
            request_id: 43,
            source_session_id: "session-1".to_string(),
            project_path: "/workspace/project".to_string(),
            action: crate::app::state::QuickMessageGitCommitAction::StageAllAndCommit,
        });
    let chat = vec![message(
        ChatRole::Assistant,
        "```json\n{\"title\":\"feat(chat): add quick actions\",\"summary\":\"Generate commit metadata with AI before submitting changes.\"}\n```",
    )];

    let task = super::complete_quick_message_handoff(&mut app, 43, "session-1", &chat)
        .expect("git commit handoff should complete");

    assert!(app.session_state.quick_message_handoff.is_none());
    assert_eq!(app.git.git_commit_type, None);
    assert_eq!(app.git.git_commit_scope, "");
    assert_eq!(app.git.git_commit_message, "feat(chat): add quick actions");
    assert_eq!(
        app.git.git_commit_description,
        "Generate commit metadata with AI before submitting changes."
    );
    assert_eq!(app.git.git_commit_description_editor.text(), app.git.git_commit_description);
    assert!(matches!(
        collect_task_messages(task).await.as_slice(),
        [Message::Git(__inner)]
     if matches!(__inner.as_ref(), crate::app::message::GitMessage::CommitAll)));

    app.session_state.quick_message_handoff =
        Some(QuickMessageHandoffState::WaitingForGitCommitMessage {
            request_id: 45,
            source_session_id: "session-1".to_string(),
            project_path: "/workspace/project".to_string(),
            action: crate::app::state::QuickMessageGitCommitAction::CommitSelected,
        });
    let task = super::complete_quick_message_handoff(&mut app, 45, "session-1", &chat)
        .expect("selected commit handoff should complete");
    assert!(matches!(
        collect_task_messages(task).await.as_slice(),
        [Message::Git(__inner)]
     if matches!(__inner.as_ref(), crate::app::message::GitMessage::CommitSelected)));
}

#[tokio::test(flavor = "multi_thread")]
async fn invalid_generated_git_commit_message_does_not_dispatch_commit() {
    let (mut app, _) = crate::app::App::new();
    app.session_state.quick_message_handoff =
        Some(QuickMessageHandoffState::WaitingForGitCommitMessage {
            request_id: 44,
            source_session_id: "session-1".to_string(),
            project_path: "/workspace/project".to_string(),
            action: crate::app::state::QuickMessageGitCommitAction::CommitSelected,
        });
    let chat = vec![message(ChatRole::Assistant, "{\"title\":\"\",\"summary\":\"\"}")];

    let task = super::complete_quick_message_handoff(&mut app, 44, "session-1", &chat)
        .expect("invalid result should produce warning task");
    let messages = collect_task_messages(task).await;

    assert!(app.session_state.quick_message_handoff.is_none());
    assert!(!app.git.git_commit_in_progress);
    assert!(messages.iter().all(|message| !matches!(message, Message::Git(_))));
    assert!(
        app.toast_state
            .active_toast
            .as_ref()
            .is_some_and(|toast| toast.message.contains("未执行提交"))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn generated_git_commit_message_rejects_a_switched_worktree() {
    let (mut app, _) = crate::app::App::new();
    app.navigation_tabs.project_path = Some("/workspace/other".to_string());
    app.session_state.quick_message_handoff =
        Some(QuickMessageHandoffState::WaitingForGitCommitMessage {
            request_id: 46,
            source_session_id: "session-1".to_string(),
            project_path: "/workspace/project".to_string(),
            action: crate::app::state::QuickMessageGitCommitAction::StageAllAndCommit,
        });
    let chat = vec![message(
        ChatRole::Assistant,
        "{\"title\":\"feat: safe commit\",\"summary\":\"Keep the generated commit scoped.\"}",
    )];

    let task = super::complete_quick_message_handoff(&mut app, 46, "session-1", &chat)
        .expect("worktree mismatch should produce warning task");
    let messages = collect_task_messages(task).await;

    assert!(app.session_state.quick_message_handoff.is_none());
    assert!(!app.git.git_commit_in_progress);
    assert!(messages.iter().all(|message| !matches!(message, Message::Git(_))));
    assert!(
        app.toast_state
            .active_toast
            .as_ref()
            .is_some_and(|toast| toast.message.contains("工作树已切换"))
    );
}

fn session_info(id: &str, directory: &str, parent_id: Option<&str>) -> session_info::Info {
    session_info::Info {
        id: id.to_string(),
        slug: id.to_string(),
        project_id: "project".to_string(),
        directory: directory.to_string(),
        parent_id: parent_id.map(str::to_string),
        summary: None,
        share: None,
        title: id.to_string(),
        version: "1".to_string(),
        time: session_info::TimeInfo { created: 1, updated: 1, compacting: None, archived: None },
        permission: None,
        fork_execution_started: None,
        revert: None,
    }
}

#[test]
fn plan_run_session_started_registers_without_leaving_parent() {
    let (mut app, _) = crate::app::App::new();
    let directory = "/workspace/demo";
    app.navigation_tabs.project_path = Some(directory.to_string());
    app.session_state.active_session_id = Some("main-session".to_string());
    app.session_state.sessions = vec![session_info("main-session", directory, None)];
    app.chat_view.chat = vec![message(ChatRole::User, "主会话任务")];
    app.chat_view.chat_message_ids = vec![None];
    let parent_runtime = app.get_session_runtime_mut("main-session");
    parent_runtime.request_lifecycle.is_requesting = true;
    parent_runtime.request_lifecycle.active_agent_request = Some(agent_request(42, "main-session"));

    let _register_task = super::handle_plan_run_session_started(
        &mut app,
        42,
        "main-session".to_string(),
        "task-1-plan".to_string(),
        "规划 · task-1".to_string(),
        directory.to_string(),
        "实现需求".to_string(),
    );

    assert_eq!(app.session_state.active_session_id.as_deref(), Some("main-session"));
    let child = app
        .session_state
        .sessions
        .iter()
        .find(|session| session.id == "task-1-plan")
        .expect("planning child should be listed");
    assert_eq!(child.parent_id.as_deref(), Some("main-session"));
    assert_eq!(child.title, "规划 · task-1");
    assert!(child.is_plan_run());
    assert!(app.get_session_runtime("task-1-plan").request_lifecycle.is_requesting);
    assert!(app.get_session_runtime("task-1-plan").stream_save.dirty_records.is_empty());
    assert_eq!(app.chat_view.chat, vec![message(ChatRole::User, "主会话任务")]);
    assert_eq!(
        app.cached_chat_messages("task-1-plan")
            .expect("planning chat should be cached")
            .iter()
            .cloned()
            .collect::<Vec<_>>(),
        vec![message(ChatRole::User, "实现需求")]
    );

    let _delta_task = super::handle_agent_session_delta(
        &mut app,
        "task-1-plan".to_string(),
        "<think>规划中</think>开始拆分".to_string(),
    );

    assert_eq!(app.chat_view.chat, vec![message(ChatRole::User, "主会话任务")]);
    let planning_chat = app
        .cached_chat_messages("task-1-plan")
        .expect("planning delta should stay in the child cache");
    assert_eq!(planning_chat.len(), 2);
    assert_eq!(planning_chat[1].role, ChatRole::Assistant);
    assert!(planning_chat[1].content.contains("开始拆分"));

    let _finish_task = super::handle_plan_run_session_finished(&mut app, "task-1-plan".to_string());
    assert!(!app.get_session_runtime("task-1-plan").request_lifecycle.is_requesting);
    assert!(
        app.get_session_runtime("main-session").request_lifecycle.active_agent_request.is_some(),
        "registering the child must not detach the main plan-run request"
    );
}

#[test]
fn plan_run_subtask_session_registers_streams_and_finishes_in_background() {
    let (mut app, _) = crate::app::App::new();
    let directory = "/workspace/demo";
    app.navigation_tabs.project_path = Some(directory.to_string());
    app.session_state.active_session_id = Some("main-session".to_string());
    app.session_state.sessions = vec![session_info("main-session", directory, None)];
    app.chat_view.chat = vec![message(ChatRole::User, "主会话任务")];
    app.chat_view.chat_message_ids = vec![None];
    let parent_runtime = app.get_session_runtime_mut("main-session");
    parent_runtime.request_lifecycle.is_requesting = true;
    parent_runtime.request_lifecycle.active_agent_request = Some(agent_request(42, "main-session"));

    let _register_task = super::handle_plan_run_session_started(
        &mut app,
        42,
        "main-session".to_string(),
        "task-1-sub-1".to_string(),
        "实现入口".to_string(),
        directory.to_string(),
        "实现入口".to_string(),
    );
    let _delta_task = super::handle_agent_session_delta(
        &mut app,
        "task-1-sub-1".to_string(),
        "正在实现".to_string(),
    );

    assert_eq!(app.session_state.active_session_id.as_deref(), Some("main-session"));
    assert_eq!(app.chat_view.chat, vec![message(ChatRole::User, "主会话任务")]);
    let child = app
        .workspace_state
        .project_sessions
        .get(directory)
        .and_then(|sessions| sessions.iter().find(|session| session.id == "task-1-sub-1"))
        .expect("execution child should be registered");
    assert_eq!(child.title, "实现入口");
    assert_eq!(child.parent_id.as_deref(), Some("main-session"));
    assert!(app.get_session_runtime("task-1-sub-1").request_lifecycle.is_requesting);
    let child_chat =
        app.cached_chat_messages("task-1-sub-1").expect("execution child chat should be cached");
    assert_eq!(child_chat.len(), 2);
    assert_eq!(child_chat[1].content, "正在实现");

    let _finish_task =
        super::handle_plan_run_session_finished(&mut app, "task-1-sub-1".to_string());

    assert!(!app.get_session_runtime("task-1-sub-1").request_lifecycle.is_requesting);
    assert!(
        app.get_session_runtime("main-session").request_lifecycle.active_agent_request.is_some()
    );
}

#[test]
fn chat_scroll_semantics_stream_growth_keeps_manual_scroll_top() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "session-1".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat = vec![
        message(ChatRole::User, "question"),
        message(ChatRole::Assistant, "answer"),
        message(ChatRole::User, "follow-up"),
        message(ChatRole::Assistant, "streaming"),
    ];
    app.chat_view.chat_message_ids = vec![None; app.chat_view.chat.len()];
    app.chat_view.chat_auto_scroll = false;
    app.chat_view.chat_virtualizer =
        ChatVirtualizer::from_estimated_heights(&[100.0, 120.0, 100.0, 180.0]);
    app.chat_view.chat_virtualizer.set_viewport_height(220.0);
    app.chat_view.chat_virtualizer.set_scroll_top_px(140.0);
    app.sync_chat_virtualizer_compat_fields();
    app.get_session_runtime_mut(&session_id).request_lifecycle.active_agent_request =
        Some(agent_request(42, &session_id));
    let before_scroll_top = app.chat_view.chat_virtualizer.scroll_top_px();

    let _task = super::handle_agent_stream_delta(&mut app, 42, " delta".to_string());

    assert!(!app.chat_view.chat_auto_scroll);
    assert_eq!(app.chat_view.chat_virtualizer.scroll_mode(), ChatScrollMode::Anchored);
    assert_eq!(app.chat_view.chat_virtualizer.scroll_top_px(), before_scroll_top);
    assert!(app.chat_view.chat.last().unwrap().content.ends_with(" delta"));
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn stream_delta_defers_session_save_off_update_path() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "session-1".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat = vec![message(ChatRole::User, "question")];
    app.chat_view.chat_message_ids = vec![None; app.chat_view.chat.len()];
    app.get_session_runtime_mut(&session_id).request_lifecycle.active_agent_request =
        Some(agent_request(42, &session_id));
    let save_calls = Arc::new(AtomicUsize::new(0));
    let observed_save_calls = Arc::clone(&save_calls);

    let _task = super::super::with_save_session_hook(
        move |_, _| {
            observed_save_calls.fetch_add(1, Ordering::SeqCst);
            None
        },
        || super::handle_agent_stream_delta(&mut app, 42, " delta".to_string()),
    );

    assert_eq!(save_calls.load(Ordering::SeqCst), 0);
    assert_eq!(app.chat_view.chat.last().unwrap().content, " delta");
}

#[test]
fn active_stream_followup_deltas_are_coalesced_until_flush() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "session-1".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat = vec![message(ChatRole::User, "question")];
    app.chat_view.chat_message_ids = vec![None; app.chat_view.chat.len()];
    app.get_session_runtime_mut(&session_id).request_lifecycle.active_agent_request =
        Some(agent_request(42, &session_id));

    let first_task = super::queue_agent_stream_delta(&mut app, 42, "hello".to_string());
    let second_task = super::queue_agent_stream_delta(&mut app, 42, " world".to_string());
    let third_task = super::queue_agent_stream_delta(&mut app, 42, "!".to_string());

    assert!(first_task.units() > 0);
    assert!(second_task.units() > 0);
    assert_eq!(third_task.units(), 0);

    let generation = app.chat_interaction.chat_autoscroll_generation;
    app.chat_interaction.chat_stream_autoscroll_last_ms = u64::MAX;
    let _flush_task = super::flush_agent_stream_delta(&mut app, session_id.clone());
    assert_eq!(app.chat_view.chat.last().unwrap().content, "hello world!");
    assert_eq!(app.chat_interaction.chat_autoscroll_generation, generation);
}

#[test]
fn active_stream_applies_first_delta_without_flush_timer() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "active-session".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat = vec![message(ChatRole::User, "question")];
    app.chat_view.chat_message_ids = vec![None];
    app.get_session_runtime_mut(&session_id).request_lifecycle.active_agent_request =
        Some(agent_request(42, &session_id));

    let first_task = super::queue_agent_stream_delta(&mut app, 42, "hello".to_string());

    assert!(first_task.units() > 0, "the applied delta should schedule UI and save work");

    let second_task = super::queue_agent_stream_delta(&mut app, 42, " world".to_string());
    assert!(second_task.units() > 0, "the second delta should schedule the merge timer");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn stream_redraw_targets_only_windows_with_applied_content() {
    use crate::app::state::window_state::MainWindowState;

    let (mut app, _) = crate::app::App::new();
    let primary = iced::window::Id::unique();
    let other = iced::window::Id::unique();
    app.register_primary_window(primary);
    app.session_state.active_session_id = Some("current".into());
    let mut state = MainWindowState::new_default();
    state.active_session_id = Some("background".into());
    app.insert_secondary_window(other, state);
    app.get_session_runtime_mut("current").request_lifecycle.active_agent_request =
        Some(agent_request(42, "current"));

    let _ = super::queue_agent_stream_delta(&mut app, 42, "first".into());
    assert_eq!(app.main_windows.take_redraw_requests(), vec![primary]);

    let _ = super::queue_agent_stream_delta(&mut app, 42, " buffered".into());
    let _ = super::queue_agent_session_delta(&mut app, "background".into(), "answer".into());
    assert!(app.main_windows.take_redraw_requests().is_empty());

    let _ = super::flush_agent_stream_delta(&mut app, "background".into());
    assert_eq!(app.main_windows.take_redraw_requests(), vec![other]);
    let _ = super::flush_agent_stream_delta(&mut app, "current".into());
    assert_eq!(app.main_windows.take_redraw_requests(), vec![primary]);
    let _ = super::flush_agent_stream_delta(&mut app, "current".into());
    assert!(app.main_windows.take_redraw_requests().is_empty());
}

#[test]
fn buffered_tool_event_starts_on_its_own_line() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "session-1".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat = vec![message(ChatRole::User, "question")];
    app.chat_view.chat_message_ids = vec![None];
    app.get_session_runtime_mut(&session_id).request_lifecycle.active_agent_request =
        Some(agent_request(42, &session_id));

    let _ = super::queue_agent_stream_delta(&mut app, 42, "Checking".to_string());
    let _ = super::queue_agent_stream_delta(&mut app, 42, " the repo.".to_string());
    let _ = super::queue_agent_tool_delta(&mut app, 42, "tool execute\n{}\n".to_string());
    let _ = super::queue_agent_stream_delta(&mut app, 42, "Done.".to_string());
    let _ = super::flush_agent_stream_delta(&mut app, session_id.clone());

    let runtime = app.get_session_runtime_mut(&session_id);
    assert!(runtime.pending_stream_delta.is_empty());
    assert!(!runtime.stream_delta_flush_scheduled);
    assert_eq!(app.chat_view.chat.len(), 2);
    assert_eq!(app.chat_view.chat.last().unwrap().role, ChatRole::Assistant);
}

#[test]
fn active_stream_terminal_flushes_pending_delta() {
    fn active_app(request_id: u64) -> crate::app::App {
        let (mut app, _) = crate::app::App::new();
        let session_id = format!("active-session-{request_id}");
        app.session_state.active_session_id = Some(session_id.clone());
        app.session_state.sessions = vec![session_info(&session_id, "/workspace/demo", None)];
        app.chat_view.chat = vec![message(ChatRole::User, "question")];
        app.chat_view.chat_message_ids = vec![None];
        let runtime = app.get_session_runtime_mut(&session_id);
        runtime.request_lifecycle.is_requesting = true;
        runtime.request_lifecycle.active_agent_request =
            Some(agent_request(request_id, &session_id));
        app
    }

    fn queue_first_and_pending(app: &mut crate::app::App, request_id: u64) {
        let session_id = app.session_state.active_session_id.clone().unwrap();
        let _first_task = super::queue_agent_stream_delta(app, request_id, "hello".to_string());
        assert_eq!(app.chat_view.chat.last().unwrap().content, "hello");
        let _merge_timer = super::queue_agent_stream_delta(app, request_id, " tail".to_string());
        assert_eq!(app.get_session_runtime(&session_id).pending_stream_delta, " tail");
    }

    fn assert_flushed(app: &crate::app::App) {
        let session_id = app.session_state.active_session_id.as_deref().unwrap();
        assert_eq!(
            app.chat_view
                .chat
                .iter()
                .find(|message| message.role == ChatRole::Assistant)
                .unwrap()
                .content,
            "hello tail"
        );
        assert!(app.get_session_runtime(session_id).pending_stream_delta.is_empty());
        let runtime = app.get_session_runtime(session_id);
        assert!(!runtime.stream_delta_flush_scheduled);
        assert!(runtime.stream_save.dirty_records.is_empty());
        assert!(runtime.stream_save.in_flight.is_none());
        assert!(!runtime.stream_save.flush_scheduled);
    }

    let mut done_app = active_app(42);
    queue_first_and_pending(&mut done_app, 42);
    let _terminal_task = super::handle_agent_stream_done(
        &mut done_app,
        42,
        crate::app::models::TokenUsage::default(),
        None,
        None,
    );
    assert_flushed(&done_app);

    let mut error_app = active_app(43);
    queue_first_and_pending(&mut error_app, 43);
    let _terminal_task = super::handle_agent_stream_error(&mut error_app, 43, "failed".to_string());
    assert_flushed(&error_app);

    let mut cancelled_app = active_app(44);
    queue_first_and_pending(&mut cancelled_app, 44);
    let _terminal_task = super::super::handle_agent_stream_cancelled(&mut cancelled_app, 44, None);
    assert_flushed(&cancelled_app);
}

#[tokio::test(flavor = "multi_thread")]
#[cfg(not(target_arch = "wasm32"))]
async fn stream_session_delta_save_sends_dirty_entry_only() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "background-session".to_string();
    app.session_state.active_session_id = Some("foreground-session".to_string());
    app.session_state.sessions = vec![session_info(&session_id, "/workspace/demo", None)];
    app.store_session_chat_snapshot(
        session_id.clone(),
        crate::app::session::shared_chat_messages(vec![message(ChatRole::User, "question")]),
        vec![None],
    );
    app.get_session_runtime_mut(&session_id).request_lifecycle.active_agent_request =
        Some(workflow_parent_request(42, &session_id));

    let first_save =
        super::handle_agent_session_delta(&mut app, session_id.clone(), "hello".into());
    let duplicate_save =
        super::handle_agent_session_delta(&mut app, session_id.clone(), " world".into());

    assert!(first_save.units() > 0, "the first delta should schedule a save flush");
    assert_eq!(
        duplicate_save.units(),
        0,
        "a second delta inside the debounce window must not schedule another full save"
    );
    assert_eq!(
        app.cached_chat_messages(&session_id).unwrap().last().unwrap().content,
        "hello world"
    );
    let runtime = app.get_session_runtime(&session_id);
    let dirty = runtime.stream_save.dirty_records.first().expect("dirty record");
    assert_eq!(dirty.seq_no, 1);
    assert_eq!(dirty.message.content, "hello world");
    assert_eq!(runtime.stream_save.revision, 2);
}

#[test]
fn stream_session_delta_save_forces_terminal_flush() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "background-session".to_string();
    app.session_state.active_session_id = Some("foreground-session".to_string());
    app.session_state.sessions = vec![session_info(&session_id, "/workspace/demo", None)];
    app.store_session_chat_snapshot(
        session_id.clone(),
        crate::app::session::shared_chat_messages(vec![message(ChatRole::User, "question")]),
        vec![None],
    );
    let runtime = app.get_session_runtime_mut(&session_id);
    runtime.request_lifecycle.is_requesting = true;
    runtime.request_lifecycle.active_agent_request = Some(workflow_parent_request(43, &session_id));

    let _ = super::handle_agent_session_delta(&mut app, session_id.clone(), "latest".into());
    let duplicate_save =
        super::handle_agent_session_delta(&mut app, session_id.clone(), " delta".into());
    let terminal_save = super::handle_agent_stream_done(
        &mut app,
        43,
        crate::app::models::TokenUsage::default(),
        None,
        None,
    );
    assert_eq!(duplicate_save.units(), 0);
    assert!(terminal_save.units() > 0, "the terminal path must force a final save");
    assert_eq!(
        app.cached_chat_messages(&session_id).unwrap().last().unwrap().content,
        "latest delta"
    );
    assert!(app.get_session_runtime(&session_id).stream_save.in_flight.is_some());
}

#[test]
fn stream_session_delta_save_preserves_newer_revision() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "session-revision".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.session_state.sessions = vec![session_info(&session_id, "/workspace/demo", None)];
    app.chat_view.chat = vec![message(ChatRole::Assistant, "first")];
    app.chat_view.chat_message_ids = vec![Some("assistant-1".into())];
    app.get_session_runtime_mut(&session_id).request_lifecycle.active_agent_request =
        Some(workflow_parent_request(77, &session_id));
    super::mark_agent_stream_session_dirty(&mut app, &session_id, 0, 10, None);
    let _ = super::save_latest_agent_stream_session(&mut app, &session_id);
    app.chat_view.chat[0].content.push_str(" newer");
    super::mark_agent_stream_session_dirty(&mut app, &session_id, 0, 11, None);
    let (_, revision, updated_ms) =
        app.get_session_runtime(&session_id).stream_save.in_flight.unwrap();
    let _ = super::handle_agent_stream_session_delta_saved(
        &mut app,
        session_id.clone(),
        77,
        revision,
        updated_ms,
        Ok(()),
    );
    assert_eq!(
        app.get_session_runtime(&session_id)
            .stream_save
            .dirty_records
            .first()
            .unwrap()
            .message
            .content,
        "first newer"
    );
}

#[test]
fn stream_session_delta_save_never_loads_full_session() {
    let source = include_str!("stream_events.rs");
    let body = source
        .split("fn save_latest_agent_stream_session")
        .nth(1)
        .unwrap()
        .split("pub(super) fn handle_agent_stream_session_delta_saved")
        .next()
        .unwrap();
    assert!(!body.contains("load_session_or_default"));
    assert!(!body.contains("save_session_task"));
}

#[test]
fn stream_session_delta_save_retries_after_failure() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "session-retry".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.session_state.sessions = vec![session_info(&session_id, "/workspace/demo", None)];
    app.chat_view.chat = vec![message(ChatRole::Assistant, "retry me")];
    app.chat_view.chat_message_ids = vec![None];
    app.get_session_runtime_mut(&session_id).request_lifecycle.active_agent_request =
        Some(workflow_parent_request(88, &session_id));
    super::mark_agent_stream_session_dirty(&mut app, &session_id, 0, 10, None);
    let _ = super::save_latest_agent_stream_session(&mut app, &session_id);
    let (_, revision, updated_ms) =
        app.get_session_runtime(&session_id).stream_save.in_flight.unwrap();

    let retry = super::handle_agent_stream_session_delta_saved(
        &mut app,
        session_id.clone(),
        88,
        revision,
        updated_ms,
        Err(desktop_session::session_gateway::SessionMessageDeltaSaveError::Other(
            "temporary outage".to_string(),
        )),
    );

    let runtime = app.get_session_runtime(&session_id);
    assert!(!runtime.stream_save.dirty_records.is_empty());
    assert!(runtime.stream_save.flush_scheduled);
    assert!(retry.units() > 0);
}

#[test]
fn stale_stream_session_delta_rebases_before_retry() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "session-stale".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.session_state.sessions = vec![session_info(&session_id, "/workspace/demo", None)];
    app.chat_view.chat = vec![message(ChatRole::Assistant, "retry me")];
    app.chat_view.chat_message_ids = vec![None];
    app.get_session_runtime_mut(&session_id).request_lifecycle.active_agent_request =
        Some(workflow_parent_request(89, &session_id));
    super::mark_agent_stream_session_dirty(&mut app, &session_id, 0, 10, None);
    let _ = super::save_latest_agent_stream_session(&mut app, &session_id);
    let (_, revision, updated_ms) =
        app.get_session_runtime(&session_id).stream_save.in_flight.unwrap();

    let retry = super::handle_agent_stream_session_delta_saved(
        &mut app,
        session_id.clone(),
        89,
        revision,
        updated_ms,
        Err(desktop_session::session_gateway::SessionMessageDeltaSaveError::Stale {
            stored_updated_ms: 4_200_000_000_042,
            stored_message_count: 1,
        }),
    );

    let runtime = app.get_session_runtime(&session_id);
    assert_eq!(runtime.stream_save.expected_updated_ms, 4_200_000_000_042);
    assert!(runtime.stream_save.flush_scheduled);
    assert!(retry.units() > 0);
    assert_eq!(runtime.stream_save.dirty_records[0].message.content, "retry me");
    let _ = super::flush_agent_stream_session_save(&mut app, session_id.clone());
    let (generation, revision, updated_ms) =
        app.get_session_runtime(&session_id).stream_save.in_flight.unwrap();
    assert!(updated_ms > 4_200_000_000_042);
    let _ = super::handle_agent_stream_session_delta_saved(
        &mut app,
        session_id.clone(),
        generation,
        revision,
        updated_ms,
        Ok(()),
    );
    assert!(app.get_session_runtime(&session_id).stream_save.dirty_records.is_empty());
}

#[test]
fn active_stream_delta_updates_tail_without_replacing_chat_vector() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "session-1".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat = Vec::with_capacity(4);
    app.chat_view.chat.push(message(ChatRole::User, "question"));
    app.chat_view.chat_message_ids = vec![Some("user-id".to_string())];
    app.chat_view.chat_auto_scroll = false;
    app.chat_view.chat_virtualizer = ChatVirtualizer::from_estimated_heights(&[100.0]);
    app.chat_view.chat_virtualizer.set_viewport_height(220.0);
    app.chat_view.chat_virtualizer.set_scroll_top_px(0.0);
    app.sync_chat_virtualizer_compat_fields();
    app.get_session_runtime_mut(&session_id).request_lifecycle.active_agent_request =
        Some(agent_request(42, &session_id));

    let chat_ptr = app.chat_view.chat.as_ptr();
    let chat_capacity = app.chat_view.chat.capacity();

    let _task = super::handle_agent_stream_delta(&mut app, 42, "hello".to_string());

    assert_eq!(app.chat_view.chat.as_ptr(), chat_ptr);
    assert_eq!(app.chat_view.chat.capacity(), chat_capacity);
    assert_eq!(app.chat_view.chat.len(), 2);
    assert_eq!(app.chat_view.chat[0].content, "question");
    assert_eq!(app.chat_view.chat[1].role, ChatRole::Assistant);
    assert_eq!(app.chat_view.chat[1].content, "hello");
    assert_eq!(app.chat_view.chat_message_ids, vec![Some("user-id".to_string()), None]);
    assert_eq!(app.chat_view.chat_virtualizer.scroll_mode(), ChatScrollMode::Anchored);
    app.store_session_chat_snapshot(
        session_id.clone(),
        crate::app::session::shared_chat_messages(vec![
            message(ChatRole::User, "question"),
            message(ChatRole::Assistant, "stale"),
        ]),
        vec![Some("user-id".to_string()), None],
    );

    let _task = super::handle_agent_stream_delta(&mut app, 42, " world".to_string());

    assert_eq!(app.chat_view.chat.as_ptr(), chat_ptr);
    assert_eq!(app.chat_view.chat.capacity(), chat_capacity);
    assert_eq!(app.chat_view.chat.len(), 2);
    assert_eq!(app.chat_view.chat[1].content, "hello world");
    assert_eq!(app.chat_view.chat_message_ids, vec![Some("user-id".to_string()), None]);
    assert_eq!(app.chat_view.chat_virtualizer.scroll_mode(), ChatScrollMode::Anchored);
    assert_eq!(app.active_shared_chat_messages()[1].content, "hello world");
}

#[test]
fn active_stream_following_tail_preserves_height_storage_and_borrows_runtime() {
    use crate::app::components::chat_panel::performance;

    let (mut app, _) = crate::app::App::new();
    let session_id = "stream-work-budget".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat = vec![message(ChatRole::User, "question")];
    app.chat_view.chat_message_ids = vec![Some("user-id".to_string())];
    app.chat_view.chat_auto_scroll = true;
    app.chat_view.chat_virtualizer = ChatVirtualizer::from_estimated_heights(&[100.0]);
    app.chat_view.chat_virtualizer.set_viewport_height(220.0);
    app.sync_chat_virtualizer_compat_fields();
    let runtime = app.get_session_runtime_mut(&session_id);
    runtime.request_lifecycle.active_agent_request = Some(agent_request(42, &session_id));
    runtime.request_lifecycle.is_requesting = true;
    runtime.input_editor = iced::widget::text_editor::Content::with_text(&"中文草稿".repeat(1000));

    let _ = super::handle_agent_stream_delta(&mut app, 42, "开始".to_string());
    let heights_ptr = app.chat_view.chat_message_estimated_heights.as_ptr();
    performance::reset();
    for _ in 0..32 {
        let _ = super::handle_agent_stream_delta(&mut app, 42, "继续\n".to_string());
        assert_eq!(app.chat_view.chat_message_estimated_heights.as_ptr(), heights_ptr);
    }
    assert_eq!(performance::snapshot().runtime_clones, 0);
    assert_eq!(performance::snapshot().chat_message_clone_bytes, 0);
    assert_eq!(app.chat_view.chat[1].content, format!("开始{}", "继续\n".repeat(32)));
    let runtime = &app.session_state.session_runtime_states[&session_id];
    assert!(runtime.stream_save.dirty_records.is_empty());
    assert!(!runtime.stream_save.flush_scheduled);
    assert_eq!(app.chat_view.chat_virtualizer.scroll_mode(), ChatScrollMode::TailSticky);
    assert_eq!(
        app.chat_view.chat_virtualizer.scroll_top_px(),
        app.chat_view.chat_virtualizer.max_scroll_top_px()
    );
}

#[test]
fn active_stream_save_snapshot_preserves_replacements_and_restarts_after_ack() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "stream-save-prefix".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat = vec![message(ChatRole::User, "question")];
    app.get_session_runtime_mut(&session_id).request_lifecycle.active_agent_request =
        Some(workflow_parent_request(42, &session_id));

    let _ = super::handle_agent_stream_delta(&mut app, 42, "中文".into());
    let _ = super::handle_agent_stream_delta(
        &mut app,
        42,
        "tool shell\n{\"tool_call_id\":\"call-1\",\"status\":\"a\"}\n".into(),
    );
    assert_eq!(
        app.session_state.session_runtime_states[&session_id].stream_save.dirty_records[0]
            .message
            .content,
        app.chat_view.chat[1].content
    );
    let _ = super::handle_agent_workflow_node_update(
        &mut app,
        42,
        "tool shell\n{\"tool_call_id\":\"call-1\",\"status\":\"b\"}\n".into(),
    );
    let _ = super::handle_agent_stream_delta(&mut app, 42, "<think>思考".into());
    let dirty =
        &app.session_state.session_runtime_states[&session_id].stream_save.dirty_records[0].message;
    assert_eq!(dirty.content, app.chat_view.chat[1].content);
    assert!(dirty.content.contains("\"status\":\"b\""));
    assert_eq!(dirty.think_timing.len(), app.chat_view.chat[1].think_timing.len());

    app.get_session_runtime_mut(&session_id).stream_save.dirty_records.clear();
    let _ = super::handle_agent_stream_delta(&mut app, 42, "</think>完成".into());
    let dirty =
        &app.session_state.session_runtime_states[&session_id].stream_save.dirty_records[0].message;
    assert_eq!(dirty.content, app.chat_view.chat[1].content);
    assert!(dirty.content.starts_with("中文\ntool shell"));
}

#[test]
fn tail_message_prewarm_does_not_mark_chunk_state() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "session-1".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat = vec![message(ChatRole::User, "question")];
    app.chat_view.chat_message_ids = vec![None; app.chat_view.chat.len()];
    app.chat_view.chat_auto_scroll = true;
    app.chat_view.chat_virtualizer = ChatVirtualizer::from_estimated_heights(&[100.0]);
    app.chat_view.chat_virtualizer.set_viewport_height(400.0);
    app.chat_view.chat_virtualizer.set_scroll_top_px(0.0);
    app.sync_chat_virtualizer_compat_fields();
    app.get_session_runtime_mut(&session_id).request_lifecycle.active_agent_request =
        Some(agent_request(42, &session_id));

    let first_task = super::handle_agent_stream_delta(&mut app, 42, "hello".to_string());
    let second_task = super::handle_agent_stream_delta(&mut app, 42, " world".to_string());

    assert!(first_task.units() > second_task.units(), "only one tail prewarm should be in flight");
    assert!(app.chat_view.active_session_view_state.preparing_chat_ui_chunks.is_empty());
    assert!(app.chat_view.active_session_view_state.dirty_preparing_chat_ui_chunks.is_empty());
    assert_eq!(app.chat_view.chat.last().unwrap().content, "hello world");
}

#[test]
fn active_stream_follows_tail_once_the_focused_turn_outgrows_the_viewport() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "session-1".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat = vec![
        message(ChatRole::Assistant, "old answer"),
        message(ChatRole::Assistant, "more history"),
        message(ChatRole::User, "new question"),
        message(ChatRole::Assistant, ""),
    ];
    app.chat_view.chat_message_ids = vec![None; app.chat_view.chat.len()];
    app.chat_view.chat_auto_scroll = false;
    app.chat_view.chat_virtualizer =
        ChatVirtualizer::from_estimated_heights(&[180.0, 180.0, 100.0, 0.0]);
    app.chat_view.chat_virtualizer.set_viewport_height(300.0);
    app.chat_view.chat_virtualizer.focus_turn_on_user(2);
    app.sync_chat_virtualizer_compat_fields();
    app.get_session_runtime_mut(&session_id).request_lifecycle.active_agent_request =
        Some(agent_request(42, &session_id));
    let anchored_top = app.chat_view.chat_virtualizer.scroll_top_px();

    let _task = super::handle_agent_stream_delta(&mut app, 42, "growing answer".to_string());

    assert_eq!(app.chat_view.chat_virtualizer.turn_focus_user_index(), Some(2));
    assert_eq!(app.chat_view.chat_virtualizer.scroll_top_px(), anchored_top);
    assert!(!app.chat_view.chat_auto_scroll);

    app.chat_interaction.chat_stream_autoscroll_last_ms = u64::MAX;
    let task = super::handle_agent_stream_delta(&mut app, 42, "more lines\n".repeat(20));

    assert!(task.units() > 0);
    assert!(app.chat_view.chat_auto_scroll);
    let view = &app.chat_view.chat_virtualizer;
    assert_eq!(view.turn_focus_user_index(), None);
    assert_eq!(view.scroll_mode(), ChatScrollMode::TailSticky);
    assert!(view.scroll_top_px() > anchored_top);
    assert_eq!(view.scroll_top_px(), view.max_scroll_top_px());
}

#[test]
fn stream_handlers_reject_unknown_request_without_mutating_chat() {
    let (mut app, _) = crate::app::App::new();
    app.chat_view.chat = vec![message(ChatRole::User, "kept")];
    app.chat_view.chat_message_ids = vec![Some("kept-id".to_string())];

    let _delta = super::handle_agent_stream_delta(&mut app, 404, "ignored".to_string());
    let _workflow =
        super::handle_agent_workflow_node_update(&mut app, 404, "tool shell\n{}\n".to_string());
    let _done = super::handle_agent_stream_done(
        &mut app,
        404,
        crate::app::models::TokenUsage::default(),
        Some("assistant-id".to_string()),
        Some("parent-id".to_string()),
    );
    let _error = super::handle_agent_stream_error(&mut app, 404, "ignored".to_string());

    assert_eq!(app.chat_view.chat.len(), 1);
    assert_eq!(app.chat_view.chat[0].role, ChatRole::User);
    assert_eq!(app.chat_view.chat[0].content, "kept");
    assert_eq!(app.chat_view.chat_message_ids, vec![Some("kept-id".to_string())]);
}

#[test]
fn inactive_stream_updates_cached_snapshot_without_touching_active_chat() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "background-session".to_string();
    app.session_state.active_session_id = Some("active-session".to_string());
    app.chat_view.chat = vec![message(ChatRole::User, "active")];
    app.chat_view.chat_message_ids = vec![Some("active-id".to_string())];
    app.store_session_chat_snapshot(
        session_id.clone(),
        crate::app::session::shared_chat_messages(vec![message(ChatRole::User, "background")]),
        vec![Some("background-id".to_string())],
    );
    app.get_session_runtime_mut(&session_id).request_lifecycle.active_agent_request =
        Some(agent_request(42, &session_id));

    let _delta = super::handle_agent_stream_delta(&mut app, 42, "answer".to_string());
    let tool_block = "tool workflow_node\n{\"tool_call_id\":\"node-1\",\"status\":\"running\"}\n";
    let _workflow = super::handle_agent_workflow_node_update(&mut app, 42, tool_block.to_string());

    let cached = app.cached_chat_messages(&session_id).unwrap();
    assert_eq!(cached.len(), 2);
    assert_eq!(cached[0].role, ChatRole::User);
    assert_eq!(cached[0].content, "background");
    assert_eq!(cached[1].role, ChatRole::Assistant);
    assert!(cached[1].content.starts_with("answer\n"));
    assert!(cached[1].content.contains("\"tool_call_id\":\"node-1\""));
    assert_eq!(
        app.cached_chat_message_ids(&session_id).unwrap(),
        vec![Some("background-id".to_string()), None]
    );
    assert_eq!(app.chat_view.chat.len(), 1);
    assert_eq!(app.chat_view.chat[0].role, ChatRole::User);
    assert_eq!(app.chat_view.chat[0].content, "active");
    assert_eq!(app.chat_view.chat_message_ids, vec![Some("active-id".to_string())]);
}

#[test]
fn stream_done_clears_active_request_and_applies_ids_and_usage() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "session-1".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat =
        vec![message(ChatRole::User, "question"), message(ChatRole::Assistant, "answer")];
    app.chat_view.chat_message_ids = vec![None, None];
    app.popover_visibility.send_mode = true;
    let runtime = app.get_session_runtime_mut(&session_id);
    runtime.request_lifecycle.is_requesting = true;
    runtime.request_lifecycle.active_agent_request = Some(agent_request(42, &session_id));
    app.chat_view.active_session_view_state.steps = vec![crate::app::models::ChatSessionStep {
        index: 1,
        turn_id: None,
        started_ms: 10,
        finished_ms: Some(20),
        start_snapshot_path: None,
        finish_snapshot_path: None,
        usage: crate::app::models::TokenUsage::default(),
        cost_usd: None,
        finish_reason: Some("stop".to_string()),
        model: Some("provider/model".to_string()),
        tool_timings: Vec::new(),
    }];
    let usage = crate::app::models::TokenUsage {
        input_tokens: 11,
        output_tokens: 22,
        cached_tokens: 3,
        reasoning_tokens: 4,
    };

    let _task = super::handle_agent_stream_done(
        &mut app,
        42,
        usage.clone(),
        Some("assistant-id".to_string()),
        Some("parent-id".to_string()),
    );

    assert_eq!(app.chat_view.usage, usage);
    assert_eq!(
        app.chat_view.active_session_view_state.steps[0].turn_id.as_deref(),
        Some("assistant-id")
    );
    assert!(!app.popover_visibility.send_mode);
}

#[test]
fn processing_timing_stream_done_closes_active_and_background_cycles() {
    let (mut app, _) = crate::app::App::new();
    let active_id = "active-session".to_string();
    app.session_state.active_session_id = Some(active_id.clone());
    let mut active_assistant = message(ChatRole::Assistant, "answer");
    active_assistant.processing_timing = Some(session_ui_types::ProcessingTiming {
        started_ms: 100,
        completed_ms: None,
        processing_elapsed_ms: None,
        llm_elapsed_ms: None,
    });
    app.chat_view.chat = vec![active_assistant];
    app.chat_view.chat_message_ids = vec![None];
    app.get_session_runtime_mut(&active_id).request_lifecycle.active_agent_request =
        Some(agent_request(41, &active_id));

    let _ = super::handle_agent_stream_done(
        &mut app,
        41,
        crate::app::models::TokenUsage::default(),
        None,
        None,
    );
    assert!(app.chat_view.chat[0].processing_timing.as_ref().unwrap().completed_ms.is_some());

    let background_id = "background-session".to_string();
    let mut background_assistant = message(ChatRole::Assistant, "background answer");
    background_assistant.processing_timing = Some(session_ui_types::ProcessingTiming {
        started_ms: 200,
        completed_ms: None,
        processing_elapsed_ms: None,
        llm_elapsed_ms: None,
    });
    app.store_session_chat_snapshot(
        background_id.clone(),
        crate::app::session::shared_chat_messages(vec![background_assistant]),
        vec![None],
    );
    app.get_session_runtime_mut(&background_id).request_lifecycle.active_agent_request =
        Some(agent_request(42, &background_id));

    let _ = super::handle_agent_stream_done(
        &mut app,
        42,
        crate::app::models::TokenUsage::default(),
        None,
        None,
    );
    assert!(
        app.cached_chat_messages(&background_id).unwrap()[0]
            .processing_timing
            .as_ref()
            .unwrap()
            .completed_ms
            .is_some()
    );
}

#[test]
fn inactive_stream_done_updates_cached_ids_and_marks_unseen_success() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "background-session".to_string();
    app.session_state.active_session_id = Some("active-session".to_string());
    app.chat_view.chat = vec![message(ChatRole::User, "active")];
    app.chat_view.chat_message_ids = vec![Some("active-id".to_string())];
    app.store_session_chat_snapshot(
        session_id.clone(),
        crate::app::session::shared_chat_messages(vec![
            message(ChatRole::User, "background question"),
            message(ChatRole::Assistant, "background answer"),
        ]),
        vec![None, None],
    );
    let runtime = app.get_session_runtime_mut(&session_id);
    runtime.request_lifecycle.is_requesting = true;
    runtime.request_lifecycle.active_agent_request = Some(agent_request(42, &session_id));

    let _task = super::handle_agent_stream_done(
        &mut app,
        42,
        crate::app::models::TokenUsage::default(),
        Some("assistant-id".to_string()),
        Some("parent-id".to_string()),
    );

    assert_eq!(app.chat_view.chat, vec![message(ChatRole::User, "active")]);
    assert_eq!(app.chat_view.chat_message_ids, vec![Some("active-id".to_string())]);
    assert_eq!(
        app.cached_chat_message_ids(&session_id).unwrap(),
        vec![Some("parent-id".to_string()), Some("assistant-id".to_string())]
    );
    let runtime = app.get_session_runtime(&session_id);
    assert!(!runtime.request_lifecycle.is_requesting);
    assert!(runtime.has_unseen_success);
    assert!(runtime.request_lifecycle.active_agent_request.is_none());
}

#[test]
fn active_stream_error_appends_system_message_and_clears_request_state() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "session-1".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat = vec![message(ChatRole::User, "question")];
    app.chat_view.chat_message_ids = vec![Some("user-id".to_string())];
    app.popover_visibility.send_mode = true;
    let runtime = app.get_session_runtime_mut(&session_id);
    runtime.request_lifecycle.is_requesting = true;
    runtime.request_lifecycle.active_agent_request = Some(agent_request(42, &session_id));

    let _task = super::handle_agent_stream_error(&mut app, 42, "gateway failed".to_string());

    assert_eq!(app.chat_view.chat.last().map(|entry| entry.role), Some(ChatRole::System));
    assert_eq!(
        app.chat_view.chat.last().map(|entry| entry.content.as_str()),
        Some("gateway failed")
    );
    assert_eq!(app.chat_view.chat_message_ids, vec![Some("user-id".to_string()), None]);
    assert!(!app.popover_visibility.send_mode);
    assert!(app.toast_state.active_toast.is_some());
    let runtime = app.get_session_runtime(&session_id);
    assert!(!runtime.request_lifecycle.is_requesting);
    assert!(runtime.request_lifecycle.active_agent_request.is_none());
}

#[test]
fn persisted_stream_error_updates_active_and_cached_ids() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "session-1";
    let request_id = 42;
    app.session_state.active_session_id = Some(session_id.to_owned());
    app.chat_view.chat = vec![message(ChatRole::User, "query"), message(ChatRole::Assistant, "")];
    app.chat_view.chat_message_ids = vec![None, None];
    let runtime = app.get_session_runtime_mut(session_id);
    runtime.request_lifecycle.is_requesting = true;
    runtime.request_lifecycle.active_agent_request = Some(agent_request(request_id, session_id));
    runtime.stream_save.seq_base = 10;

    let _ = super::super::update(
        &mut app,
        super::super::ChatMessage::AgentStreamTurnFailed {
            id: request_id,
            error: "model failed".into(),
            assistant_id: "assistant-id".into(),
            user_id: "user-id".into(),
        },
    );
    let expected_ids = vec![Some("user-id".to_owned()), Some("assistant-id".to_owned())];
    assert_eq!(app.chat_view.chat_message_ids, expected_ids);
    assert_eq!(app.cached_chat_message_ids(session_id).unwrap(), expected_ids);
    let save = &app.get_session_runtime(session_id).stream_save;
    assert!(save.in_flight.is_none());
    assert!(save.dirty_records.is_empty());
    assert_eq!(app.chat_view.chat[1].content, "model failed");
}

#[test]
fn processing_timing_stream_error_closes_and_saves_background_cycle() {
    let (mut app, _) = crate::app::App::new();
    let active_id = "active-session".to_string();
    app.session_state.active_session_id = Some(active_id.clone());
    let mut active_assistant = message(ChatRole::Assistant, "active partial");
    active_assistant.processing_timing = Some(session_ui_types::ProcessingTiming {
        started_ms: 250,
        completed_ms: None,
        processing_elapsed_ms: None,
        llm_elapsed_ms: None,
    });
    app.chat_view.chat = vec![active_assistant];
    app.chat_view.chat_message_ids = vec![None];
    app.get_session_runtime_mut(&active_id).request_lifecycle.active_agent_request =
        Some(agent_request(42, &active_id));

    let _ = super::handle_agent_stream_error(&mut app, 42, "active failed".to_string());

    assert!(app.chat_view.chat[0].processing_timing.as_ref().unwrap().completed_ms.is_some());
    assert_eq!(app.chat_view.chat[1].role, ChatRole::System);

    let session_id = "background-session".to_string();
    let mut assistant = message(ChatRole::Assistant, "partial");
    assistant.processing_timing = Some(session_ui_types::ProcessingTiming {
        started_ms: 300,
        completed_ms: None,
        processing_elapsed_ms: None,
        llm_elapsed_ms: None,
    });
    app.store_session_chat_snapshot(
        session_id.clone(),
        crate::app::session::shared_chat_messages(vec![assistant]),
        vec![None],
    );
    app.get_session_runtime_mut(&session_id).request_lifecycle.active_agent_request =
        Some(agent_request(43, &session_id));

    let _ = super::handle_agent_stream_error(&mut app, 43, "failed".to_string());

    let cached = app.cached_chat_messages(&session_id).expect("background cache should be saved");
    assert_eq!(cached.len(), 2);
    assert!(cached[0].processing_timing.as_ref().unwrap().completed_ms.is_some());
    assert_eq!(cached[1].role, ChatRole::System);
    assert_eq!(cached[1].content, "failed");
}

#[test]
fn post_tool_round_waits_for_the_persisted_cancel_before_guidance_and_resume() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "session-1".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.navigation_tabs.project_path = Some("/repo".to_string());
    let mut assistant = message(ChatRole::Assistant, "tool round");
    assistant.processing_timing = Some(session_ui_types::ProcessingTiming {
        started_ms: 400,
        completed_ms: None,
        processing_elapsed_ms: None,
        llm_elapsed_ms: None,
    });
    app.chat_view.chat = vec![message(ChatRole::User, "question"), assistant];
    app.chat_view.chat_message_ids = vec![None, None];
    let runtime = app.get_session_runtime_mut(&session_id);
    runtime.request_lifecycle.is_requesting = true;
    runtime.request_lifecycle.active_agent_request = Some(agent_request(44, &session_id));
    runtime.request_lifecycle.queue.push(queue_item(ChatSendBehavior::Guide));

    let stop = super::handle_agent_post_tool_round(&mut app, 44, session_id.clone(), 1);
    assert_eq!(stop.units(), 1);
    let lifecycle = app.get_session_runtime(&session_id).request_lifecycle;
    assert_eq!(lifecycle.active_agent_request.unwrap().id, 44);
    assert_eq!(lifecycle.queue.len(), 1);
    assert!(app.chat_view.chat[1].processing_timing.as_ref().unwrap().completed_ms.is_none());
    assert_eq!(super::handle_agent_post_tool_round(&mut app, 44, session_id.clone(), 1).units(), 0);

    super::super::update(
        &mut app,
        super::super::ChatMessage::AgentStreamCancelled(
            44,
            Some(("assistant-1".into(), "user-1".into())),
        ),
    );

    let timings = app
        .chat_view
        .chat
        .iter()
        .filter_map(|message| message.processing_timing.as_ref())
        .collect::<Vec<_>>();
    assert_eq!(timings.len(), 2);
    assert_eq!(timings[0].started_ms, 400);
    assert!(timings[0].completed_ms.is_some());
    assert!(timings[1].completed_ms.is_none());
    let lifecycle = app.get_session_runtime(&session_id).request_lifecycle;
    assert_eq!(lifecycle.request_started_ms, timings[1].started_ms);
    assert_ne!(lifecycle.active_agent_request.unwrap().id, 44);
    assert_eq!(lifecycle.queue.len(), 1);
    assert!(lifecycle.queue[0].resume_history_only);
    let history = lifecycle.queue[0].request_history_override.as_ref().unwrap();
    assert_eq!(history[1].content, "tool round");
    assert_eq!(app.chat_view.chat_message_ids[1].as_deref(), Some("assistant-1"));
}

#[test]
fn active_stream_error_humanizes_payload_too_large_and_shows_toast() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "session-1".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat = vec![message(ChatRole::User, "question")];
    app.chat_view.chat_message_ids = vec![Some("user-id".to_string())];
    let runtime = app.get_session_runtime_mut(&session_id);
    runtime.request_lifecycle.is_requesting = true;
    runtime.request_lifecycle.active_agent_request = Some(agent_request(42, &session_id));

    let _task = super::handle_agent_stream_error(
        &mut app,
        42,
        "gateway stream failed: 413 Payload Too Large Failed to buffer the request body: length limit exceeded"
            .to_string(),
    );

    let expected =
        "请求内容过大（图片或会话历史超出网关限制），请压缩图片、减少附件数量或开启新会话后重试";
    assert_eq!(app.chat_view.chat.last().map(|entry| entry.content.as_str()), Some(expected));
    let toast = app.toast_state.active_toast.as_ref().expect("toast should show");
    assert_eq!(toast.message, expected);
    assert_eq!(toast.kind, crate::app::state::ToastKind::Error);
    let runtime = app.get_session_runtime(&session_id);
    assert!(!runtime.request_lifecycle.is_requesting);
    assert!(runtime.request_lifecycle.active_agent_request.is_none());
}

#[test]
fn missing_request_stream_error_clears_active_requesting_and_shows_toast() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "session-1".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    let runtime = app.get_session_runtime_mut(&session_id);
    runtime.request_lifecycle.is_requesting = true;
    runtime.request_lifecycle.active_agent_request = None;

    let _task = super::handle_agent_stream_error(
        &mut app,
        99,
        "gateway stream failed: 413 Payload Too Large".to_string(),
    );

    let expected =
        "请求内容过大（图片或会话历史超出网关限制），请压缩图片、减少附件数量或开启新会话后重试";
    let toast = app.toast_state.active_toast.as_ref().expect("toast should show");
    assert_eq!(toast.message, expected);
    assert!(app.chat_view.chat.is_empty());
}

#[test]
fn post_tool_round_rejects_mismatched_or_inactive_session() {
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("active-session".to_string());
    app.get_session_runtime_mut("request-session").request_lifecycle.active_agent_request =
        Some(agent_request(42, "request-session"));

    let _mismatched =
        super::handle_agent_post_tool_round(&mut app, 42, "other-session".to_string(), 1);
    let _inactive =
        super::handle_agent_post_tool_round(&mut app, 42, "request-session".to_string(), 1);

    assert!(
        app.get_session_runtime("request-session").request_lifecycle.active_agent_request.is_some()
    );
    assert!(app.get_session_runtime("request-session").request_lifecycle.queue.is_empty());
}

#[test]
fn context_loaded_adds_visible_agents_read_card() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "session-1".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat =
        vec![message(ChatRole::User, "question"), message(ChatRole::Assistant, "")];
    app.chat_view.chat_message_ids = vec![Some("user-id".to_string()), None];
    app.get_session_runtime_mut(&session_id).request_lifecycle.active_agent_request =
        Some(agent_request(42, &session_id));

    let _task = super::handle_agent_context_loaded(
        &mut app,
        42,
        vec![
            "/workspace/AGENTS.md".to_string(),
            "/workspace/AGENTS.md".to_string(),
            "/agent-workspace/SOUL.md".to_string(),
        ],
    );

    let content = &app.chat_view.chat.last().expect("assistant message").content;
    assert!(content.starts_with("tool read\n"));
    assert!(content.contains(r#"\"filePath\":\"/workspace/AGENTS.md\""#));
    assert!(content.contains(r#"\"filePath\":\"/agent-workspace/SOUL.md\""#));
    assert!(content.contains(r#""status":"completed""#));
    assert_eq!(content.matches("tool read\n").count(), 2);
}

#[test]
fn streamed_tail_invalidates_stale_display_and_copy_caches_before_done() {
    use crate::app::components::chat_panel::message_view::{
        build_render_cache_entry, hash_chat_content,
    };

    let (mut app, _) = crate::app::App::new();
    let session_id = "live-cache".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat =
        vec![message(ChatRole::User, "question"), message(ChatRole::Assistant, "old")];
    app.chat_view.chat_message_ids = vec![None, None];
    app.get_session_runtime_mut(&session_id).request_lifecycle.active_agent_request =
        Some(agent_request(42, &session_id));
    app.get_session_runtime_mut(&session_id).request_lifecycle.is_requesting = true;
    app.chat_view.chat_render_cache.insert(
        0,
        build_render_cache_entry("question", "question", hash_chat_content("question"), false),
    );

    for delta in [" first", " second"] {
        let old = app.chat_view.chat[1].content.clone();
        let hash = hash_chat_content(&old);
        app.chat_view
            .chat_render_cache
            .insert(1, build_render_cache_entry(&old, &old, hash, false));
        app.chat_view.chat_visible_text_cache = vec![Some("question".into()), Some(old.clone())];
        app.chat_view.chat_copy_hash_cache = vec![Some(hash_chat_content("question")), Some(hash)];
        let _ = super::queue_agent_stream_delta(&mut app, 42, delta.into());
        let _ = super::flush_agent_stream_delta(&mut app, session_id.clone());
        let expected = format!("{old}{delta}");
        assert_eq!(app.chat_view.chat[1].content, expected);
        let entry = app
            .chat_view
            .chat_render_cache
            .get(&1)
            .expect("streaming flush should incrementally update chat_render_cache");
        assert!(entry.streaming.is_some());
        assert_eq!(entry.display_text, expected);
        assert_eq!(app.chat_view.chat_visible_text_cache[1].as_deref(), Some(expected.as_str()));
        assert_eq!(app.chat_view.chat_copy_hash_cache[1], entry.copy_content_hash);
        assert_ne!(app.chat_view.chat_copy_hash_cache[1], Some(hash));
        assert!(app.chat_view.chat_render_cache.contains_key(&0));
        assert_eq!(app.chat_view.chat_visible_text_cache[0].as_deref(), Some("question"));
        assert!(app.get_session_runtime(&session_id).request_lifecycle.is_requesting);
    }
}

#[test]
fn streamed_tail_reuses_incremental_render_cache_across_flushes() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "incremental-stream".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat = vec![message(ChatRole::User, "hi"), message(ChatRole::Assistant, "")];
    app.chat_view.chat_message_ids = vec![None, None];
    app.get_session_runtime_mut(&session_id).request_lifecycle.active_agent_request =
        Some(agent_request(77, &session_id));
    app.get_session_runtime_mut(&session_id).request_lifecycle.is_requesting = true;

    let _ = super::queue_agent_stream_delta(&mut app, 77, "paragraph one\n\n".into());
    let _ = super::flush_agent_stream_delta(&mut app, session_id.clone());
    let first_entry = app
        .chat_view
        .chat_render_cache
        .get(&1)
        .expect("first flush populates streaming render cache");
    assert!(first_entry.streaming.is_some());
    assert_eq!(first_entry.display_text, "paragraph one");

    let _ = super::queue_agent_stream_delta(&mut app, 77, "paragraph two".into());
    let _ = super::flush_agent_stream_delta(&mut app, session_id.clone());
    let second_entry = app
        .chat_view
        .chat_render_cache
        .get(&1)
        .expect("second flush preserves and updates streaming render cache");
    let streaming = second_entry.streaming.as_ref().expect("streaming cache state preserved");
    assert_eq!(streaming.raw_len, app.chat_view.chat[1].content.len());
    assert_eq!(second_entry.display_text, "paragraph one\n\nparagraph two");
    assert_eq!(
        app.chat_view.chat_visible_text_cache[1].as_deref(),
        Some("paragraph one\n\nparagraph two")
    );
    assert_eq!(app.chat_view.chat_copy_hash_cache[1], second_entry.copy_content_hash);
}

#[test]
fn compaction_error_and_cancel_settle_active_and_background_status() {
    for active in [true, false] {
        for cancelled in [true, false] {
            let (mut app, _) = crate::app::App::new();
            let session_id = "compaction-target".to_string();
            app.session_state.active_session_id =
                Some(if active { session_id.clone() } else { "other".to_string() });
            let runtime = app.get_session_runtime_mut(&session_id);
            runtime.request_lifecycle.is_requesting = true;
            runtime.request_lifecycle.active_agent_request = Some(agent_request(42, &session_id));
            let _ = super::handle_agent_compaction_status(&mut app, 42, false);
            if cancelled {
                let _ = super::super::handle_agent_stream_cancelled(&mut app, 42, None);
            } else {
                let _ = super::handle_agent_stream_error(
                    &mut app,
                    42,
                    "模型响应超时（90 秒无响应）".to_string(),
                );
            }
            assert!(app.get_session_runtime(&session_id).pending_compaction_status_index.is_none());
            if active {
                assert!(!app.chat_view.chat.is_empty());
            } else {
                assert!(!app.session_state.session_chat_cache.get(&session_id).unwrap().is_empty());
            }
            assert!(!app.get_session_runtime(&session_id).request_lifecycle.is_requesting);
            assert!(
                app.get_session_runtime(&session_id)
                    .request_lifecycle
                    .active_agent_request
                    .is_none()
            );
            if !active {
                assert!(app.chat_view.chat.is_empty());
            }
        }
    }
}

fn recovery_notice_event(
    session: &str,
    phase: gateway_chat_stream::GatewayModelRecoveryPhase,
    attempt: u64,
) -> gateway_chat_stream::GatewayModelRecoveryEvent {
    gateway_chat_stream::GatewayModelRecoveryEvent {
        session_id: session.into(),
        attempt,
        max_attempts: 3,
        wait_ms: 500,
        phase,
        reason: "配置暂时不可读".into(),
        next_action: "检查模型配置".into(),
    }
}

#[test]
fn recovery_notice_waiting_deduplicates_and_keeps_request_busy() {
    use gateway_chat_stream::GatewayModelRecoveryPhase::Waiting;
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("notice".into());
    app.get_session_runtime_mut("notice").request_lifecycle.active_agent_request =
        Some(agent_request(42, "notice"));
    app.get_session_runtime_mut("notice").request_lifecycle.is_requesting = true;
    let event = recovery_notice_event("notice", Waiting, 1);
    let _ = super::handle_agent_model_recovery(&mut app, 42, event.clone());
    let toast = app.toast_state.active_toast.as_ref().unwrap().clone();
    assert!(toast.message.contains("正在重试 1/3，等待 500ms，原因：配置暂时不可读"));
    let _ = super::handle_agent_model_recovery(&mut app, 42, event);
    assert_eq!(app.toast_state.active_toast.as_ref().unwrap().id, toast.id);
    assert!(app.chat_view.chat.is_empty());
}

#[test]
fn recovery_notice_recovered_cancelled_and_done_clear_waiting() {
    use gateway_chat_stream::GatewayModelRecoveryPhase::{Cancelled, Recovered, Waiting};
    for phase in [Recovered, Cancelled] {
        let (mut app, _) = crate::app::App::new();
        app.session_state.active_session_id = Some("notice".into());
        app.get_session_runtime_mut("notice").request_lifecycle.active_agent_request =
            Some(agent_request(42, "notice"));
        let _ = super::handle_agent_model_recovery(
            &mut app,
            42,
            recovery_notice_event("notice", Waiting, 1),
        );
        let _ = super::handle_agent_model_recovery(
            &mut app,
            42,
            recovery_notice_event("notice", phase, 1),
        );
        assert!(
            crate::app::components::chat_panel::message_view::recovery_notice_text(&app).is_none()
        );
        let _ = super::handle_agent_stream_done(&mut app, 42, Default::default(), None, None);
        assert!(app.get_session_runtime("notice").model_recovery.is_none());
    }
}

#[test]
fn recovery_notice_stopped_preserves_actual_attempts_and_action() {
    use gateway_chat_stream::GatewayModelRecoveryPhase::Stopped;
    for attempt in [0, 1, 3] {
        let (mut app, _) = crate::app::App::new();
        app.session_state.active_session_id = Some("notice".into());
        app.get_session_runtime_mut("notice").request_lifecycle.active_agent_request =
            Some(agent_request(42, "notice"));
        let _ = super::handle_agent_model_recovery(
            &mut app,
            42,
            recovery_notice_event("notice", Stopped, attempt),
        );
        let _ = super::handle_agent_stream_error(&mut app, 42, "模型错误".into());
        let content = &app.chat_view.chat.last().unwrap().content;
        assert!(content.contains("检查模型配置"));
        assert!(content.contains(if attempt <= 1 {
            "未重试"
        } else {
            "已尝试 3 次（重试 2 次）"
        }));
        assert!(app.get_session_runtime("notice").model_recovery.is_none());
    }
}

#[test]
fn recovery_notice_background_and_old_request_do_not_pollute_active_request() {
    use gateway_chat_stream::GatewayModelRecoveryPhase::Waiting;
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("active".into());
    app.get_session_runtime_mut("active").request_lifecycle.active_agent_request =
        Some(agent_request(43, "active"));
    app.get_session_runtime_mut("background").request_lifecycle.active_agent_request =
        Some(agent_request(42, "background"));
    let _ = super::handle_agent_model_recovery(
        &mut app,
        42,
        recovery_notice_event("background", Waiting, 1),
    );
    assert!(app.toast_state.active_toast.is_none());
    assert!(crate::app::components::chat_panel::message_view::recovery_notice_text(&app).is_none());
    let _ = super::handle_agent_model_recovery(
        &mut app,
        43,
        recovery_notice_event("background", Waiting, 1),
    );
    let _ = super::handle_agent_model_recovery(
        &mut app,
        41,
        recovery_notice_event("active", Waiting, 1),
    );
    assert!(app.get_session_runtime("active").model_recovery.is_none());
    assert!(app.get_session_runtime("background").model_recovery.is_some());
}

#[test]
fn recovery_notice_cancel_terminal_and_old_error_keep_new_request() {
    use gateway_chat_stream::GatewayModelRecoveryPhase::Waiting;
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("notice".into());
    app.get_session_runtime_mut("notice").request_lifecycle.active_agent_request =
        Some(agent_request(42, "notice"));
    let _ = super::handle_agent_model_recovery(
        &mut app,
        42,
        recovery_notice_event("notice", Waiting, 1),
    );
    let _ = super::super::handle_agent_stream_cancelled(&mut app, 42, None);
    assert!(app.get_session_runtime("notice").model_recovery.is_none());
    app.get_session_runtime_mut("notice").request_lifecycle.active_agent_request =
        Some(agent_request(43, "notice"));
    app.get_session_runtime_mut("notice").request_lifecycle.is_requesting = true;
    let _ = super::handle_agent_stream_error(&mut app, 42, "旧请求错误".into());
    assert!(app.get_session_runtime("notice").request_lifecycle.is_requesting);
    assert_eq!(
        app.get_session_runtime("notice")
            .request_lifecycle
            .active_agent_request
            .as_ref()
            .unwrap()
            .id,
        43
    );
    assert!(app.chat_view.chat.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn recovery_notice_chinese_text_draws_in_light_and_dark_themes() {
    use iced::advanced::{Layout, layout, renderer::Headless, widget::Tree};
    use iced::{Color, Font, Pixels, Size, Theme, mouse};
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("notice".into());
    app.get_session_runtime_mut("notice").request_lifecycle.active_agent_request =
        Some(agent_request(42, "notice"));
    let _ = super::handle_agent_model_recovery(
        &mut app,
        42,
        recovery_notice_event("notice", gateway_chat_stream::GatewayModelRecoveryPhase::Waiting, 1),
    );
    for (name, theme) in [("light", Theme::Light), ("dark", Theme::Dark)] {
        let mut renderer =
            <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
                .await
                .unwrap();
        let mut element =
            crate::app::components::chat_panel::message_view::recovery_notice_view(&app);
        let mut tree = Tree::new(element.as_widget());
        let viewport = iced::Rectangle::with_size(Size::new(720.0, 120.0));
        let node = element.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, viewport.size()),
        );
        element.as_widget().draw(
            &tree,
            &mut renderer,
            &theme,
            &iced::advanced::renderer::Style::default(),
            Layout::new(&node),
            mouse::Cursor::Unavailable,
            &viewport,
        );
        let pixels = renderer.screenshot(Size::new(720, 120), 1.0, Color::TRANSPARENT);
        assert!(pixels.chunks_exact(4).any(|pixel| pixel[3] > 0));
        image::save_buffer(
            format!("/tmp/vw-recovery-notice-{name}.png"),
            &pixels,
            720,
            120,
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
}

#[test]
fn stream_session_delta_save_keeps_retrying_when_conflict_recovery_advances() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "concurrent-writes".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat = vec![message(ChatRole::Assistant, "unsaved")];
    app.get_session_runtime_mut(&session_id).request_lifecycle.active_agent_request =
        Some(workflow_parent_request(42, &session_id));
    super::mark_agent_stream_session_dirty(&mut app, &session_id, 0, 10, None);
    let _ = super::save_latest_agent_stream_session(&mut app, &session_id);

    for stored_updated_ms in 42..48 {
        let (generation, revision, updated_ms) =
            app.get_session_runtime(&session_id).stream_save.in_flight.unwrap();
        let _ = super::handle_agent_stream_session_delta_saved(
            &mut app,
            session_id.clone(),
            generation,
            revision,
            updated_ms,
            Err(desktop_session::session_gateway::SessionMessageDeltaSaveError::Stale {
                stored_updated_ms,
                stored_message_count: 1,
            }),
        );
        let runtime = app.get_session_runtime(&session_id);
        assert_eq!(runtime.stream_save.expected_updated_ms, stored_updated_ms);
        assert_eq!(runtime.stream_save.failures, 0);
        assert!(runtime.stream_save.flush_scheduled);
        assert!(app.toast_state.active_toast.is_none());
        let _ = super::flush_agent_stream_session_save(&mut app, session_id.clone());
    }

    let (generation, revision, updated_ms) =
        app.get_session_runtime(&session_id).stream_save.in_flight.unwrap();
    let _ = super::handle_agent_stream_session_delta_saved(
        &mut app,
        session_id.clone(),
        generation,
        revision,
        updated_ms,
        Ok(()),
    );
    assert!(app.get_session_runtime(&session_id).stream_save.dirty_records.is_empty());
}

#[test]
fn stream_session_delta_save_stops_when_conflict_recovery_makes_no_progress() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "stationary-conflict".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat = vec![message(ChatRole::Assistant, "unsaved")];
    app.get_session_runtime_mut(&session_id).stream_save.expected_updated_ms = 42;
    app.get_session_runtime_mut(&session_id).request_lifecycle.active_agent_request =
        Some(workflow_parent_request(42, &session_id));
    super::mark_agent_stream_session_dirty(&mut app, &session_id, 0, 10, None);
    let _ = super::save_latest_agent_stream_session(&mut app, &session_id);
    for attempt in 1..=3 {
        let (generation, revision, updated_ms) =
            app.get_session_runtime(&session_id).stream_save.in_flight.unwrap();
        let _ = super::handle_agent_stream_session_delta_saved(
            &mut app,
            session_id.clone(),
            generation,
            revision,
            updated_ms,
            Err(desktop_session::session_gateway::SessionMessageDeltaSaveError::Stale {
                stored_updated_ms: 42,
                stored_message_count: 1,
            }),
        );
        assert_eq!(app.get_session_runtime(&session_id).stream_save.failures, attempt);
        if attempt < 3 {
            let _ = super::flush_agent_stream_session_save(&mut app, session_id.clone());
        }
    }
    assert!(!app.get_session_runtime(&session_id).stream_save.flush_scheduled);
    assert_eq!(app.get_session_runtime(&session_id).stream_save.dirty_records.len(), 1);
    assert_eq!(super::force_save_agent_stream_session(&mut app, &session_id).units(), 0);
    assert!(app.toast_state.active_toast.is_some());
}

#[test]
fn stream_session_delta_save_stops_after_three_failures() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "bounded-retry".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat = vec![message(ChatRole::Assistant, "unsaved")];
    app.get_session_runtime_mut(&session_id).request_lifecycle.active_agent_request =
        Some(workflow_parent_request(42, &session_id));
    super::mark_agent_stream_session_dirty(&mut app, &session_id, 0, 10, None);
    let _ = super::save_latest_agent_stream_session(&mut app, &session_id);
    for attempt in 0..3 {
        let (generation, revision, updated_ms) =
            app.get_session_runtime(&session_id).stream_save.in_flight.unwrap();
        let _ = super::handle_agent_stream_session_delta_saved(
            &mut app,
            session_id.clone(),
            generation,
            revision,
            updated_ms,
            Err(desktop_session::session_gateway::SessionMessageDeltaSaveError::Other(
                "offline".into(),
            )),
        );
        if attempt < 2 {
            assert!(app.get_session_runtime(&session_id).stream_save.flush_scheduled);
            let _ = super::flush_agent_stream_session_save(&mut app, session_id.clone());
        }
    }
    assert!(!app.get_session_runtime(&session_id).stream_save.flush_scheduled);
    assert_eq!(app.get_session_runtime(&session_id).stream_save.dirty_records.len(), 1);
    assert_eq!(super::force_save_agent_stream_session(&mut app, &session_id).units(), 0);
    assert!(app.toast_state.active_toast.is_some());
}

#[test]
fn stream_session_delta_save_repairs_missing_user_prefix_for_active_and_background() {
    for active in [true, false] {
        let (mut app, _) = crate::app::App::new();
        let session_id = "missing-prefix".to_string();
        let chat = vec![
            message(ChatRole::User, "old"),
            message(ChatRole::Assistant, "answer"),
            message(ChatRole::User, "new question"),
            message(ChatRole::Assistant, "new answer"),
        ];
        if active {
            app.session_state.active_session_id = Some(session_id.clone());
            app.chat_view.chat = chat;
        } else {
            app.store_session_chat_snapshot(
                session_id.clone(),
                crate::app::session::shared_chat_messages(chat),
                vec![None; 4],
            );
        }
        app.get_session_runtime_mut(&session_id).request_lifecycle.active_agent_request =
            Some(workflow_parent_request(42, &session_id));
        super::mark_agent_stream_session_dirty(&mut app, &session_id, 3, 10, None);
        let _ = super::save_latest_agent_stream_session(&mut app, &session_id);
        let (generation, revision, updated_ms) =
            app.get_session_runtime(&session_id).stream_save.in_flight.unwrap();
        let _ = super::handle_agent_stream_session_delta_saved(
            &mut app,
            session_id.clone(),
            generation,
            revision,
            updated_ms,
            Err(desktop_session::session_gateway::SessionMessageDeltaSaveError::Stale {
                stored_updated_ms: 42,
                stored_message_count: 2,
            }),
        );
        let runtime = app.get_session_runtime(&session_id);
        let user =
            runtime.stream_save.dirty_records.iter().find(|record| record.seq_no == 2).unwrap();
        assert_eq!(user.message.content, "new question");
        assert!(runtime.stream_save.flush_scheduled);
        let _ = super::flush_agent_stream_session_save(&mut app, session_id.clone());
        let (generation, revision, updated_ms) =
            app.get_session_runtime(&session_id).stream_save.in_flight.unwrap();
        let _ = super::handle_agent_stream_session_delta_saved(
            &mut app,
            session_id.clone(),
            generation,
            revision,
            updated_ms,
            Ok(()),
        );
        assert!(app.get_session_runtime(&session_id).stream_save.dirty_records.is_empty());
        assert_eq!(app.get_session_runtime(&session_id).stream_save.failures, 0);
    }
}

#[test]
fn stream_session_delta_save_uses_absolute_page_sequences() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "paged-prefix".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat =
        vec![message(ChatRole::User, "new question"), message(ChatRole::Assistant, "answer")];
    app.get_session_runtime_mut(&session_id).stream_save.seq_base = 100;
    app.get_session_runtime_mut(&session_id).request_lifecycle.active_agent_request =
        Some(workflow_parent_request(42, &session_id));
    super::mark_agent_stream_session_dirty(&mut app, &session_id, 1, 10, None);
    assert_eq!(app.get_session_runtime(&session_id).stream_save.dirty_records[0].seq_no, 101);
    let _ = super::save_latest_agent_stream_session(&mut app, &session_id);
    let (generation, revision, updated_ms) =
        app.get_session_runtime(&session_id).stream_save.in_flight.unwrap();
    let _ = super::handle_agent_stream_session_delta_saved(
        &mut app,
        session_id.clone(),
        generation,
        revision,
        updated_ms,
        Err(desktop_session::session_gateway::SessionMessageDeltaSaveError::Stale {
            stored_updated_ms: 42,
            stored_message_count: 100,
        }),
    );
    let runtime = app.get_session_runtime(&session_id);
    let user =
        runtime.stream_save.dirty_records.iter().find(|record| record.seq_no == 100).unwrap();
    assert_eq!(user.message.content, "new question");
}

#[test]
fn stream_session_delta_save_rejects_permanent_errors_without_retry() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "permanent-error".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat = vec![message(ChatRole::Assistant, "unsaved")];
    app.get_session_runtime_mut(&session_id).request_lifecycle.active_agent_request =
        Some(workflow_parent_request(42, &session_id));
    super::mark_agent_stream_session_dirty(&mut app, &session_id, 0, 10, None);
    let _ = super::save_latest_agent_stream_session(&mut app, &session_id);
    let (generation, revision, updated_ms) =
        app.get_session_runtime(&session_id).stream_save.in_flight.unwrap();
    let _ = super::handle_agent_stream_session_delta_saved(
        &mut app,
        session_id.clone(),
        generation,
        revision,
        updated_ms,
        Err(desktop_session::session_gateway::SessionMessageDeltaSaveError::Rejected(
            "invalid delta".into(),
        )),
    );
    assert!(!app.get_session_runtime(&session_id).stream_save.flush_scheduled);
    assert_eq!(super::save_latest_agent_stream_session(&mut app, &session_id).units(), 0);
    assert_eq!(app.get_session_runtime(&session_id).stream_save.dirty_records.len(), 1);
}

#[test]
fn stream_session_delta_save_stops_when_missing_prefix_is_unavailable() {
    let (mut app, _) = crate::app::App::new();
    let session_id = "unavailable-prefix".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    app.chat_view.chat = vec![message(ChatRole::Assistant, "unsaved")];
    app.get_session_runtime_mut(&session_id).stream_save.seq_base = 3;
    app.get_session_runtime_mut(&session_id).request_lifecycle.active_agent_request =
        Some(workflow_parent_request(42, &session_id));
    super::mark_agent_stream_session_dirty(&mut app, &session_id, 0, 10, None);
    let _ = super::save_latest_agent_stream_session(&mut app, &session_id);
    let (generation, revision, updated_ms) =
        app.get_session_runtime(&session_id).stream_save.in_flight.unwrap();
    let _ = super::handle_agent_stream_session_delta_saved(
        &mut app,
        session_id.clone(),
        generation,
        revision,
        updated_ms,
        Err(desktop_session::session_gateway::SessionMessageDeltaSaveError::Stale {
            stored_updated_ms: 42,
            stored_message_count: 2,
        }),
    );
    assert!(!app.get_session_runtime(&session_id).stream_save.flush_scheduled);
    assert_eq!(app.get_session_runtime(&session_id).stream_save.dirty_records.len(), 1);
    super::mark_agent_stream_session_dirty(&mut app, &session_id, 0, 11, None);
    assert_eq!(super::schedule_agent_stream_session_save(&mut app, &session_id).units(), 0);
}

#[test]
fn completed_stream_blocks_are_selectable_before_request_finishes() {
    use crate::app::components::chat_panel::{
        message_view::markdown_block_key, tool_text_support::selected_chat_text_for_message,
    };
    let (mut app, _) = crate::app::App::new();
    let session_id = "selectable-stream".to_string();
    app.session_state.active_session_id = Some(session_id.clone());
    let runtime = app.get_session_runtime_mut(&session_id);
    runtime.request_lifecycle.is_requesting = true;
    runtime.request_lifecycle.active_agent_request = Some(agent_request(42, &session_id));
    let _ = super::handle_agent_stream_delta(&mut app, 42, "<think>已完成的思考</thi".into());
    let _ = super::handle_agent_stream_delta(&mut app, 42, "nk>阶段 **说明**".into());
    assert_eq!(app.chat_view.chat_think_editors.get(&0).unwrap().text(), "已完成的思考");
    let _ = super::handle_agent_workflow_node_update(
        &mut app,
        42,
        "tool bash\n{\"id\":\"cmd-1\",\"name\":\"bash\",\"status\":\"running\"}".into(),
    );
    assert!(app.get_session_runtime(&session_id).request_lifecycle.is_requesting);
    let _ = app.update(crate::app::Message::ChatMarkdownSelectionChanged {
        session_id: Box::new(session_id.clone()),
        message_idx: 0,
        text_idx: 0,
        text: Some(Box::new("阶段 说明".into())),
    });
    assert_eq!(selected_chat_text_for_message(&app, 0).as_deref(), Some("阶段 说明"));
    let _ = super::handle_agent_stream_delta(&mut app, 42, "\n\n继续处理".into());
    let _ = super::handle_agent_workflow_node_update(
        &mut app,
        42,
        "tool bash\n{\"id\":\"cmd-2\",\"name\":\"bash\",\"status\":\"running\"}".into(),
    );
    assert_eq!(
        selected_chat_text_for_message(&app, 0).as_deref(),
        Some("阶段 说明"),
        "later blocks must preserve the selection"
    );
    assert!(app.chat_view.chat_markdown_block_editors.contains_key(&markdown_block_key(0, 1, 0)));
    let _ = super::handle_agent_stream_delta(&mut app, 42, "\n\n最终 **结论**".into());
    let _ = super::handle_agent_stream_done(&mut app, 42, Default::default(), None, None);
    assert!(!app.get_session_runtime(&session_id).request_lifecycle.is_requesting);
    assert_eq!(app.chat_view.chat_markdown_blocks[&2][0].text, "最终 结论");
}

#[test]
fn compaction_failure_preserves_prior_statuses_without_client_writes() {
    for active in [true, false] {
        let (mut app, _) = crate::app::App::new();
        let session_id = "compaction-history".to_string();
        app.session_state.active_session_id =
            Some(if active { session_id.clone() } else { "other".into() });
        let history = vec![message(ChatRole::System, "正在压缩会话")];
        if active {
            app.chat_view.chat = history;
            app.chat_view.chat_message_ids = vec![None];
        } else {
            app.store_session_chat_snapshot(
                session_id.clone(),
                crate::app::session::shared_chat_messages(history),
                vec![None],
            );
        }
        app.get_session_runtime_mut(&session_id).request_lifecycle.active_agent_request =
            Some(agent_request(42, &session_id));
        let _ = super::handle_agent_compaction_status(&mut app, 42, false);
        let _ = super::handle_agent_compaction_status(&mut app, 42, true);
        let _ = super::handle_agent_compaction_status(&mut app, 42, false);
        super::settle_interrupted_compaction(&mut app, &session_id, "会话压缩失败");
        let chat: Vec<_> = if active {
            app.chat_view.chat.clone()
        } else {
            app.session_state.session_chat_cache[&session_id].iter().cloned().collect()
        };
        assert_eq!(chat[0].content, "正在压缩会话");
        assert_eq!(chat[1].content, "压缩完成");
        assert_eq!(chat[2].content, "会话压缩失败");
        super::settle_interrupted_compaction(&mut app, &session_id, "会话压缩已取消");
        let runtime = app.get_session_runtime(&session_id);
        assert!(runtime.pending_compaction_status_index.is_none());
        assert!(runtime.stream_save.dirty_records.is_empty());
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
#[test]
fn completion_notification_is_opt_in_skips_history_and_ignores_replayed_done() {
    fn finish(enabled: bool, history_only: bool) -> usize {
        let (mut app, _) = crate::app::App::new();
        let session_id = "notification-session";
        app.general_settings.task_completion_notification = enabled;
        app.session_state.active_session_id = Some(session_id.to_owned());
        let mut request = agent_request(42, session_id);
        std::sync::Arc::get_mut(&mut request).unwrap().resume_history_only = history_only;
        let runtime = app.get_session_runtime_mut(session_id);
        runtime.request_lifecycle.is_requesting = true;
        runtime.request_lifecycle.active_agent_request = Some(request);
        let task = super::handle_agent_stream_done(&mut app, 42, Default::default(), None, None);
        let units = task.units();
        let replay = super::handle_agent_stream_done(&mut app, 42, Default::default(), None, None);
        assert_eq!(replay.units(), 0);
        units
    }
    assert_eq!(finish(true, false), finish(false, false) + 1);
    assert_eq!(finish(true, true), finish(false, true));
}

#[test]
fn todo_continuation_preserves_stream_order_for_active_and_background_sessions() {
    for active in [true, false] {
        let (mut app, _) = crate::app::App::new();
        let session_id = "todo-continuation-session".to_string();
        app.session_state.active_session_id =
            Some(if active { session_id.clone() } else { "other".into() });
        let runtime = app.get_session_runtime_mut(&session_id);
        runtime.request_lifecycle.active_agent_request = Some(agent_request(42, &session_id));
        runtime.pending_stream_delta = "**before status**".into();
        let _ = super::handle_agent_todo_continuation(&mut app, 42);
        let _ =
            super::handle_agent_session_delta(&mut app, session_id.clone(), "after status".into());
        let chat: Vec<_> = if active {
            app.chat_view.chat.clone()
        } else {
            app.session_state.session_chat_cache.get(&session_id).unwrap().iter().cloned().collect()
        };
        assert_eq!(chat.len(), 3);
        assert_eq!(chat[0].content, "**before status**");
        assert_eq!(chat[1].role, ChatRole::System);
        assert_eq!(chat[1].content, "TODO 尚未完成，正在继续推进");
        assert_eq!(chat[2].role, ChatRole::Assistant);
        assert_eq!(chat[2].content, "after status");
        let ids = if active {
            &app.chat_view.chat_message_ids
        } else {
            app.session_state.session_chat_message_id_cache.get(&session_id).unwrap()
        };
        assert_eq!(ids.len(), chat.len());
        if active {
            assert!(app.chat_view.chat_markdown_blocks[&0][0].inline[0].style.bold);
        } else {
            assert!(app.chat_view.chat.is_empty());
        }
    }
}

#[test]
fn background_stream_error_without_cache_does_not_create_error_only_history() {
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("visible".into());
    app.chat_view.chat = vec![message(ChatRole::User, "visible history")];
    let runtime = app.get_session_runtime_mut("background");
    runtime.request_lifecycle.active_agent_request = Some(agent_request(42, "background"));
    runtime.request_lifecycle.is_requesting = true;
    let _ = super::handle_agent_stream_error(
        &mut app,
        42,
        "未找到模型：deepseek/deepseek-flash".into(),
    );
    assert!(!app.session_state.session_chat_cache.contains_key("background"));
    assert!(app.get_session_runtime("background").stream_save.dirty_records.is_empty());
    assert_eq!(app.chat_view.chat[0].content, "visible history");
    assert!(!app.get_session_runtime("background").request_lifecycle.is_requesting);
}

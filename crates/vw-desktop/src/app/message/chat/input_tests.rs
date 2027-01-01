use super::ChatMessage;
use crate::app::TodoPanelPlacement;
use crate::app::components::chat_panel::message_measure::ChatMessageMeasurement;
use crate::app::components::chat_panel::virtualizer::{
    ChatScrollAnchor, ChatScrollMode, ChatVirtualizer,
};
use crate::app::models::{ChatMessage as ChatEntry, ChatRole};
use crate::app::skill_hub::{InstalledSkill, LoadState};
use crate::app::{Message, message};

fn chat_entry(role: ChatRole, content: &str) -> ChatEntry {
    ChatEntry {
        role,
        content: content.to_string(),
        model: None,
        think_timing: Vec::new(),
        processing_timing: None,
    }
}

fn copy_hash(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

#[test]
fn copy_chat_message_resolves_current_session_text_on_press() {
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("session-current".to_string());
    app.chat_view.chat.push(chat_entry(ChatRole::Assistant, "<think>hidden reasoning</think>visible answer"));

    let _ = crate::app::impls::copy_chat_message(&mut app, "session-current".to_string(), 0);

    assert_eq!(app.clipboard_state.last_copied_code_hash, Some(copy_hash("visible answer")));
}

#[test]
fn stale_chat_message_action_does_not_copy_other_session() {
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("session-new".to_string());
    app.chat_view.chat.push(chat_entry(ChatRole::Assistant, "other session text"));

    let _ = crate::app::impls::copy_chat_message(&mut app, "session-old".to_string(), 0);

    assert_eq!(app.clipboard_state.last_copied_code_hash, None);
    assert!(app.clipboard_state.last_copy_time.is_none());
}

#[test]
fn chat_message_context_menu_resolves_visible_text_and_rejects_stale_session() {
    let (mut app, _) = crate::app::App::new();
    app.session_state.active_session_id = Some("session-current".to_string());
    app.chat_view.chat.push(chat_entry(ChatRole::Assistant, "<think>hidden</think>visible"));

    let _ = super::update(
        &mut app,
        ChatMessage::OpenChatMessageContextMenu {
            target: 7,
            x: 10.0,
            y: 20.0,
            session_id: "session-current".to_string(),
            message_idx: 0,
        },
    );
    assert_eq!(app.session_state.chat_context_menu.text, "visible");

    app.session_state.chat_context_menu.text.clear();
    let _ = super::update(
        &mut app,
        ChatMessage::OpenChatMessageContextMenu {
            target: 7,
            x: 10.0,
            y: 20.0,
            session_id: "session-old".to_string(),
            message_idx: 0,
        },
    );
    assert!(app.session_state.chat_context_menu.text.is_empty());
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

#[test]
fn input_changed_updates_legacy_input_text() {
    let (mut app, _) = crate::app::App::new();

    let _ = super::update(&mut app, ChatMessage::InputChanged("hello".to_string()));

    assert_eq!(app.session_state.input_text, "hello");
}

#[test]
fn stop_plan_run_rejects_missing_and_mismatched_plan_run_targets() {
    let (mut app, _) = crate::app::App::new();

    let _ = super::update(&mut app, ChatMessage::StopPlanRun(" \t ".to_string()));
    assert!(app.toast_state.active_toast.as_ref().is_some_and(|toast| toast.message.contains("task ID 为空")));

    let _ = super::update(
        &mut app,
        ChatMessage::StopPlanRunFinished {
            task_id: "task-requested".to_string(),
            result: Ok(vw_api_task::TaskPlanRunStatusResponse {
                task_id: "task-other".to_string(),
                status: vw_api_task::TaskPlanRunStatus::Cancelled,
                current_session_id: None,
                terminal_event: None,
            }),
        },
    );
    assert!(
        app.toast_state.active_toast.as_ref().is_some_and(|toast| toast.message.contains("响应任务不匹配"))
    );
}

#[test]
fn employee_command_with_argument_replaces_draft_and_waits_for_input() {
    use desktop_session::session::agent::{EmployeeKind, EmployeeTarget};
    use iced::widget::text_editor::Content;

    let (mut app, _) = crate::app::App::new();
    let runtime = app.current_session_runtime_mut();
    runtime.employee_target = Some(EmployeeTarget {
        employee_id: "shared-employee".into(),
        kind: EmployeeKind::Shared,
    });
    runtime.input_editor = Content::with_text("旧草稿");
    app.session_state.files.push("old.txt".into());
    app.session_state.input_popovers.set_employee_commands(true);

    let _ = super::update(&mut app, ChatMessage::EmployeeCommandSelected {
        input: "/model info shiju-direct:",
        needs_argument: true,
    });

    assert_eq!(app.current_session_runtime().input_editor.text(), "/model info shiju-direct:");
    assert!(app.session_state.files.is_empty());
    assert!(!app.session_state.input_popovers.employee_commands);
    assert!(app.chat_view.chat.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn quick_message_selection_dispatches_fill_send_and_session_actions() {
    let (mut app, _) = crate::app::App::new();
    app.general_settings.quick_messages = vec![
        config_ui::QuickMessageConfig {
            text: "继续推进".to_string(),
            group: config_ui::QuickMessageGroup::General,
            kind: config_ui::QuickMessageKind::Message,
        },
        config_ui::QuickMessageConfig {
            text: "仔细检查".to_string(),
            group: config_ui::QuickMessageGroup::General,
            kind: config_ui::QuickMessageKind::FillInput,
        },
        config_ui::QuickMessageConfig {
            text: "创建新会话".to_string(),
            group: config_ui::QuickMessageGroup::Git,
            kind: config_ui::QuickMessageKind::CreateNewSession,
        },
        config_ui::QuickMessageConfig {
            text: "压缩当前会话".to_string(),
            group: config_ui::QuickMessageGroup::General,
            kind: config_ui::QuickMessageKind::SummarizeAndCreateNewSession,
        },
    ];

    let send_task = super::update(&mut app, ChatMessage::QuickMessageSelected(0));
    assert_eq!(app.current_session_runtime().input_editor.text(), "继续推进");
    assert!(matches!(
        collect_task_messages(send_task).await.as_slice(),
        [Message::Chat(__inner)]
     if matches!(__inner.as_ref(), ChatMessage::SendPressed)));

    let fill_task = super::update(&mut app, ChatMessage::QuickMessageSelected(1));
    assert_eq!(app.current_session_runtime().input_editor.text(), "继续推进\n仔细检查");
    assert!(collect_task_messages(fill_task).await.is_empty());

    app.navigation_tabs.project_path = Some("/workspace/project".to_string());
    app.session_state.active_session_id = Some("session-1".to_string());
    app.session_state.sessions.push(session_info::Info {
        id: "session-1".to_string(),
        slug: "session-1".to_string(),
        project_id: "project-1".to_string(),
        directory: "/workspace/session-worktree".to_string(),
        parent_id: None,
        summary: None,
        share: None,
        title: "Current".to_string(),
        version: "0.0.0".to_string(),
        time: session_info::TimeInfo {
            created: 1,
            updated: 1,
            compacting: None,
            archived: None,
        },
        permission: None,
        fork_execution_started: None,
        revert: None,
    });
    app.session_state.input_popovers.quick_message_group = Some(config_ui::QuickMessageGroup::Git);
    let create_task = super::update(&mut app, ChatMessage::QuickMessageSelected(2));
    assert_eq!(app.session_state.input_popovers.quick_message_group, None);
    assert!(matches!(
        collect_task_messages(create_task).await.as_slice(),
        [Message::Project(__inner)]
            if matches!(__inner.as_ref(), message::ProjectMessage::ProjectCreateSession(path) if path == "/workspace/project")));

    let summarize_task = super::update(&mut app, ChatMessage::QuickMessageSelected(3));
    assert!(matches!(
        collect_task_messages(summarize_task).await.as_slice(),
        [Message::Chat(__inner)]
            if matches!(__inner.as_ref(), ChatMessage::CompactSessionRequested { session_id, project_path } if session_id == "session-1" && project_path == "/workspace/session-worktree")));

    app.navigation_tabs.project_path = None;
    let missing_project_task = super::update(&mut app, ChatMessage::QuickMessageSelected(2));
    assert!(
        collect_task_messages(missing_project_task)
            .await
            .iter()
            .all(|message| !matches!(message, Message::Project(_)))
    );
    assert!(app.toast_state.active_toast.as_ref().is_some_and(|toast| toast.message.contains("打开项目")));

    let out_of_bounds_task = super::update(&mut app, ChatMessage::QuickMessageSelected(99));
    assert!(collect_task_messages(out_of_bounds_task).await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn quick_message_git_actions_reuse_panel_workflows_and_validate_empty_state() {
    use config_ui::{QuickMessageConfig, QuickMessageGroup, QuickMessageKind};

    let (mut app, _) = crate::app::App::new();
    app.navigation_tabs.project_path = Some("/workspace/project".to_string());
    app.general_settings.quick_messages = [
        QuickMessageKind::RefreshGitChanges,
        QuickMessageKind::SelectAllGitChanges,
        QuickMessageKind::InvertGitSelection,
        QuickMessageKind::StageAllGitChanges,
        QuickMessageKind::StageAllAndCommitGitChanges,
        QuickMessageKind::CommitSelectedGitChanges,
    ]
    .into_iter()
    .map(|kind| QuickMessageConfig {
        text: kind.label().to_string(),
        group: QuickMessageGroup::Git,
        kind,
    })
    .collect();

    let refresh =
        collect_task_messages(super::update(&mut app, ChatMessage::QuickMessageSelected(0))).await;
    assert!(matches!(
        refresh.as_slice(),
        [Message::Project(__inner)]
     if matches!(__inner.as_ref(), message::ProjectMessage::FileManagerRefreshChanges)));

    app.git.git_changed_files = vec!["src/lib.rs".to_string(), "src/main.rs".to_string()];
    let select_all =
        collect_task_messages(super::update(&mut app, ChatMessage::QuickMessageSelected(1))).await;
    assert!(matches!(
        select_all.as_slice(),
        [Message::Git(__inner)]
            if matches!(__inner.as_ref(), message::GitMessage::SelectAllVisibleFileLines(files) if files == &app.git.git_changed_files)));

    let invert =
        collect_task_messages(super::update(&mut app, ChatMessage::QuickMessageSelected(2))).await;
    assert!(matches!(
        invert.as_slice(),
        [Message::Git(__inner)]
            if matches!(__inner.as_ref(), message::GitMessage::InvertVisibleFileLines(files) if files == &app.git.git_changed_files)));

    let commit =
        collect_task_messages(super::update(&mut app, ChatMessage::QuickMessageSelected(5))).await;
    assert!(matches!(
        commit.as_slice(),
        [Message::Chat(__inner)] if matches!(__inner.as_ref(), ChatMessage::GenerateGitCommitMessage {
            project_path,
            action: crate::app::state::QuickMessageGitCommitAction::CommitSelected,
        } if project_path == "/workspace/project")));

    let stage_all =
        collect_task_messages(super::update(&mut app, ChatMessage::QuickMessageSelected(3))).await;
    assert!(matches!(stage_all.as_slice(), [Message::Git(__inner)] if matches!(__inner.as_ref(), message::GitMessage::StageAll)));

    let stage_and_commit =
        collect_task_messages(super::update(&mut app, ChatMessage::QuickMessageSelected(4))).await;
    assert!(matches!(
        stage_and_commit.as_slice(),
        [Message::Chat(__inner)] if matches!(__inner.as_ref(), ChatMessage::GenerateGitCommitMessage {
            project_path,
            action: crate::app::state::QuickMessageGitCommitAction::StageAllAndCommit,
        } if project_path == "/workspace/project")));

    app.git.git_changed_files.clear();
    let empty_selection =
        collect_task_messages(super::update(&mut app, ChatMessage::QuickMessageSelected(1))).await;
    assert!(empty_selection.iter().all(|message| !matches!(message, Message::Git(_))));
    assert!(app.toast_state.active_toast.as_ref().is_some_and(|toast| toast.message.contains("没有可选择")));
}

#[test]
fn shortcut_search_clears_on_collapse_and_menu_switch() {
    let (mut app, _) = crate::app::App::new();
    let _ = super::update(
        &mut app,
        ChatMessage::QuickMessageGroupChanged(Some(config_ui::QuickMessageGroup::General)),
    );
    let _ = super::update(&mut app, ChatMessage::ShortcutSearchChanged(Some("继续".into())));
    assert_eq!(app.session_state.input_popovers.shortcut_search.as_deref(), Some("继续"));
    app.session_state.input_popovers.set_media_shortcuts(true);
    assert_eq!(app.session_state.input_popovers.shortcut_search, None);
    let _ = super::update(&mut app, ChatMessage::ShortcutSearchChanged(Some("视频".into())));
    let _ = super::update(&mut app, ChatMessage::ShortcutSearchChanged(None));
    assert!(app.session_state.input_popovers.media_shortcuts);
    assert_eq!(app.session_state.input_popovers.shortcut_search, None);
    let _ = super::update(&mut app, ChatMessage::ShortcutSearchChanged(Some("图".into())));
    app.session_state.input_popovers.toggle_shiju_skill();
    assert_eq!(app.session_state.input_popovers.shortcut_search, None);
}

#[test]
fn quick_message_group_click_opens_and_closes_dropdown_state() {
    let (mut app, _) = crate::app::App::new();

    let _ = super::update(
        &mut app,
        ChatMessage::QuickMessageGroupChanged(Some(config_ui::QuickMessageGroup::Git)),
    );
    assert_eq!(app.session_state.input_popovers.quick_message_group, Some(config_ui::QuickMessageGroup::Git));

    let _ = super::update(&mut app, ChatMessage::QuickMessageGroupChanged(None));
    assert_eq!(app.session_state.input_popovers.quick_message_group, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn shiju_skill_selection_validates_catalog_and_toggles_multiple_items() {
    let (mut app, _) = crate::app::App::new();
    app.expert_hub.installed = LoadState::Loaded(vec![
        InstalledSkill {
            icon_url: None,
            developer_display_name: None,
            distribution_source: None,
            updated_at: None,
            force_upgrade_required: false,
            skill_id: 42,
            slug: "document-review".to_string(),
            name: "文档审查".to_string(),
            description: "审查文档内容".to_string(),
            installed_version: "1.0.0".to_string(),
            current_version: "1.0.0".to_string(),
            format: "markdown".to_string(),
            upgrade_available: false,
        },
        InstalledSkill {
            icon_url: None,
            developer_display_name: None,
            distribution_source: None,
            updated_at: None,
            force_upgrade_required: false,
            skill_id: 43,
            slug: "meeting-notes".to_string(),
            name: "会议纪要".to_string(),
            description: "整理会议纪要".to_string(),
            installed_version: "1.0.0".to_string(),
            current_version: "1.0.0".to_string(),
            format: "markdown".to_string(),
            upgrade_available: false,
        },
    ]);
    app.session_state.input_popovers.quick_message_group = Some(config_ui::QuickMessageGroup::Git);

    let load_task = super::update(&mut app, ChatMessage::ToggleShijuSkillMenu);
    assert!(app.session_state.input_popovers.shiju_skill);
    assert_eq!(app.session_state.input_popovers.quick_message_group, None);
    let messages = collect_task_messages(load_task).await;
    assert_eq!(messages.len(), 2);
    assert!(messages.iter().any(|message| matches!(
        message,
        Message::SkillHub(__inner)
     if matches!(__inner.as_ref(), message::SkillHubMessage::EnsureInstalledSkillsLoaded))));
    assert!(messages.iter().any(|message| matches!(
        message,
        Message::Account(__inner)
     if matches!(__inner.as_ref(), message::AccountMessage::PrepareNativeShijuSkill))));

    let _ = super::update(&mut app, ChatMessage::SelectShijuSkill(999));
    assert!(app.current_session_runtime().tool_selector.selected_shiju_skills().is_empty());
    assert!(app.session_state.input_popovers.shiju_skill);

    let _ = super::update(&mut app, ChatMessage::SelectShijuSkill(42));
    let _ = super::update(&mut app, ChatMessage::SelectShijuSkill(43));
    let selected = app.current_session_runtime().tool_selector.selected_shiju_skills();
    assert_eq!(selected.len(), 2);
    assert_eq!(selected[0].slug(), "document-review");
    assert_eq!(selected[1].slug(), "meeting-notes");
    assert!(app.session_state.input_popovers.shiju_skill);

    let _ = super::update(&mut app, ChatMessage::SelectShijuSkill(42));
    let selected = app.current_session_runtime().tool_selector.selected_shiju_skills();
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].skill_id(), 43);
    assert!(app.session_state.input_popovers.shiju_skill);
}

#[test]
fn scroll_changed_clamps_offsets_and_updates_autoscroll() {
    let (mut app, _) = crate::app::App::new();
    app.chat_view.chat_auto_scroll = false;

    let _ = super::update(
        &mut app,
        ChatMessage::ScrollChanged { offset_y: 1.5, absolute_offset_y: 0.0, viewport_h: -10.0 },
    );

    assert_eq!(app.chat_view.chat_scroll_offset_y, 0.0);
    assert_eq!(app.chat_view.chat_scroll_viewport_h, 0.0);
    assert!(app.chat_view.chat_auto_scroll);
}

#[test]
fn scroll_changed_preserves_absolute_position_across_height_corrections() {
    let (mut app, _) = crate::app::App::new();
    app.chat_view.chat = (0..20).map(|_| chat_entry(ChatRole::Assistant, "answer")).collect();
    app.chat_view.chat_auto_scroll = false;
    app.chat_view.chat_virtualizer = ChatVirtualizer::from_estimated_heights(&[200.0; 20]);
    app.chat_view.chat_virtualizer.set_viewport_height(600.0);
    app.chat_view.chat_virtualizer.set_scroll_top_px(1200.0);
    app.sync_chat_virtualizer_compat_fields();

    for (height, relative_y) in [(800.0, 0.25), (200.0, 0.32), (900.0, 0.24)] {
        app.chat_view.chat_virtualizer.apply_measured_height(19, height);
        let outcome = super::input::apply_chat_scroll_changed(&mut app, relative_y, 1200.0, 600.0);
        assert_eq!(app.chat_view.chat_virtualizer.scroll_top_px(), 1200.0);
        assert!(!outcome.viewport_or_offset_changed);
        assert!(!app.chat_view.chat_auto_scroll);
    }

    let outcome = super::input::apply_chat_scroll_changed(&mut app, 0.24, 1260.0, 600.0);
    assert_eq!(app.chat_view.chat_virtualizer.scroll_top_px(), 1260.0);
    assert!(outcome.viewport_or_offset_changed);
}

#[test]
fn chat_scroll_semantics_toggle_think_preserves_manual_anchor() {
    let (mut app, _) = crate::app::App::new();
    app.chat_view.chat = vec![
        chat_entry(ChatRole::User, "question"),
        chat_entry(ChatRole::Assistant, "<think>hidden reasoning</think>\nanswer"),
        chat_entry(ChatRole::User, "follow-up"),
        chat_entry(ChatRole::Assistant, "later answer"),
    ];
    app.chat_view.chat_auto_scroll = false;
    app.chat_view.chat_virtualizer = ChatVirtualizer::from_estimated_heights(&[90.0, 130.0, 90.0, 130.0]);
    app.chat_view.chat_virtualizer.set_viewport_height(180.0);
    app.chat_view.chat_virtualizer.set_scroll_top_px(105.0);
    app.sync_chat_virtualizer_compat_fields();
    let before_scroll_top = app.chat_view.chat_virtualizer.scroll_top_px();

    let _task = super::update(&mut app, ChatMessage::ToggleThink(1, 0, false));

    assert!(!app.chat_view.chat_auto_scroll);
    assert_eq!(app.chat_view.chat_virtualizer.scroll_mode(), ChatScrollMode::Anchored);
    assert_eq!(app.chat_view.chat_virtualizer.scroll_top_px(), before_scroll_top);
    assert!(app.chat_view.chat_think_expanded.contains(&((1_u64 << 32) | 0)));
}

#[test]
fn fullscreen_toggles_clear_competing_git_fullscreen_modes() {
    let (mut app, _) = crate::app::App::new();
    app.navigation_mode.workspace_mode = crate::app::state::WorkspaceMode::Code;
    app.git.git_diff_fullscreen = true;
    app.git.git_diff_half_fullscreen = true;

    let _ = super::update(&mut app, ChatMessage::ToggleFullscreen);

    assert!(app.chat_interaction.chat_panel_fullscreen);
    assert!(!app.chat_interaction.chat_panel_half_fullscreen);
    assert!(!app.git.git_diff_fullscreen);
    assert!(!app.git.git_diff_half_fullscreen);
    assert!(app.fullscreen_layout_settling);
}

#[test]
fn half_fullscreen_toggles_clear_fullscreen_mode() {
    let (mut app, _) = crate::app::App::new();
    app.navigation_mode.workspace_mode = crate::app::state::WorkspaceMode::Code;
    app.chat_interaction.chat_panel_fullscreen = true;

    let _ = super::update(&mut app, ChatMessage::ToggleHalfFullscreen);

    assert!(app.chat_interaction.chat_panel_half_fullscreen);
    assert!(!app.chat_interaction.chat_panel_fullscreen);
    assert!(app.fullscreen_layout_settling);
}

#[test]
fn work_half_fullscreen_toggles_are_mutually_exclusive_and_preserve_code_state() {
    let (mut app, _) = crate::app::App::new();
    app.navigation_mode.workspace_mode = crate::app::state::WorkspaceMode::Work;
    app.chat_interaction.chat_panel_fullscreen = true;
    app.chat_interaction.chat_panel_half_fullscreen = false;
    app.navigation_workspace.work_resource_fullscreen = true;
    app.navigation_workspace.work_resource_half_fullscreen = true;

    let _ = super::update(&mut app, ChatMessage::ToggleHalfFullscreen);

    assert!(app.navigation_workspace.work_chat_half_fullscreen);
    assert!(!app.navigation_workspace.work_chat_fullscreen);
    assert!(!app.navigation_workspace.work_resource_fullscreen);
    assert!(!app.navigation_workspace.work_resource_half_fullscreen);
    assert!(!app.is_chat_fullscreen());
    assert!(app.is_chat_half_fullscreen());
    assert!(app.chat_interaction.chat_panel_fullscreen);
    assert!(!app.chat_interaction.chat_panel_half_fullscreen);

    let _ = super::update(&mut app, ChatMessage::ToggleFullscreen);

    assert!(app.navigation_workspace.work_chat_fullscreen);
    assert!(app.is_chat_fullscreen());
    assert!(!app.is_chat_half_fullscreen());
    assert!(!app.navigation_workspace.work_chat_half_fullscreen);
    assert!(app.chat_interaction.chat_panel_fullscreen);
    assert!(!app.chat_interaction.chat_panel_half_fullscreen);
}

#[test]
fn hover_messages_set_and_clear_state() {
    let (mut app, _) = crate::app::App::new();

    let _ = super::update(&mut app, ChatMessage::ThinkHover(2, 3));
    assert_eq!(app.chat_interaction.chat_think_hovered_idx, Some((2_u64 << 32) | 3));
    let _ = super::update(&mut app, ChatMessage::ThinkHoverLeave);
    assert_eq!(app.chat_interaction.chat_think_hovered_idx, None);

    let _ = super::update(&mut app, ChatMessage::ToolHover(4, 5));
    assert_eq!(app.chat_interaction.chat_tool_hovered_idx, Some((4_u64 << 32) | 5));
    app.chat_interaction.chat_tool_file_hovered = Some("file".to_string());
    let _ = super::update(&mut app, ChatMessage::ToolHoverLeave);
    assert_eq!(app.chat_interaction.chat_tool_hovered_idx, None);
    assert_eq!(app.chat_interaction.chat_tool_file_hovered, None);
}

#[test]
fn toggle_sets_add_and_remove_keys() {
    let (mut app, _) = crate::app::App::new();

    let _ = super::update(&mut app, ChatMessage::ToggleToolFile(1, 2, "src/main.rs".to_string()));
    assert!(app.chat_view.chat_tool_file_expanded.contains("1:2:src/main.rs"));
    let _ = super::update(&mut app, ChatMessage::ToggleToolFile(1, 2, "src/main.rs".to_string()));
    assert!(!app.chat_view.chat_tool_file_expanded.contains("1:2:src/main.rs"));

    let _ = super::update(&mut app, ChatMessage::ToggleTool(3, 4));
    assert!(app.chat_view.chat_tool_expanded.contains(&((3_u64 << 32) | 4)));
    let _ = super::update(&mut app, ChatMessage::ToggleTool(3, 4));
    assert!(!app.chat_view.chat_tool_expanded.contains(&((3_u64 << 32) | 4)));

    let _ = super::update(&mut app, ChatMessage::ToggleExploreSummary(5, 6));
    assert!(app.chat_view.chat_explore_expanded.contains(&((5_u64 << 32) | 6)));
    let _ = super::update(&mut app, ChatMessage::ToggleExploreSummary(5, 6));
    assert!(!app.chat_view.chat_explore_expanded.contains(&((5_u64 << 32) | 6)));
}

#[test]
fn toggle_tool_file_preserves_scroll_anchor_and_clears_stale_height() {
    let (mut app, _) = crate::app::App::new();
    app.chat_view.chat = vec![chat_entry(ChatRole::Assistant, "tool apply_patch\n{}")];
    app.chat_view.chat_auto_scroll = false;
    app.chat_view.chat_message_measured_heights.insert(0, 88.0);
    app.chat_view.chat_virtualizer = ChatVirtualizer::from_estimated_heights(&[88.0]);
    app.chat_view.chat_virtualizer.set_viewport_height(200.0);
    app.chat_view.chat_virtualizer.preserve_anchor(ChatScrollAnchor::new(0, 12.0));
    app.sync_chat_virtualizer_compat_fields();

    let _ = super::update(&mut app, ChatMessage::ToggleToolFile(0, 0, "src/main.rs".to_string()));
    assert!(app.chat_view.chat_tool_file_expanded.contains("0:0:src/main.rs"));
    assert!(!app.chat_view.chat_message_measured_heights.contains_key(&0));
    assert_eq!(app.chat_view.chat_virtualizer.scroll_mode(), ChatScrollMode::Anchored);
    assert_eq!(app.chat_view.chat_virtualizer.anchor().map(|anchor| anchor.index), Some(0));
}

#[test]
fn todo_panel_messages_update_state_and_animation() {
    let (mut app, _) = crate::app::App::new();

    let _ = super::update(
        &mut app,
        ChatMessage::SetTodoPanelPlacement(TodoPanelPlacement::ChatTopRight),
    );
    assert_eq!(app.todo_state.chat_todo_placement, TodoPanelPlacement::ChatTopRight);
    assert!(app.todo_state.chat_todo_expanded);
    assert_eq!(app.todo_state.chat_todo_anim, 1.0);

    let _ = super::update(&mut app, ChatMessage::ToggleTodoPanel);
    assert!(!app.todo_state.chat_todo_expanded);
    let _ = super::update(&mut app, ChatMessage::TodoAnimTick);
    assert!(app.todo_state.chat_todo_anim < 1.0);
}

#[test]
fn simple_input_flags_update_directly() {
    let (mut app, _) = crate::app::App::new();

    let _ = super::update(&mut app, ChatMessage::InputAreaDragHoverChanged(true));
    assert!(app.file_tree_interaction.input_drop_hovered);
    let _ = super::update(&mut app, ChatMessage::FileReferenceHoverChanged(Some(2)));
    assert_eq!(app.input_suggestions.file_ref_hovered_index, Some(2));
    let _ = super::update(&mut app, ChatMessage::ToolFilesFilterChanged("rs".to_string()));
    assert_eq!(app.input_suggestions.tool_files_filter, "rs");
    let _ = super::update(&mut app, ChatMessage::FullscreenOverlayEntered);
    assert!(app.chat_interaction.show_chat_fullscreen_overlay);
    let _ = super::update(&mut app, ChatMessage::FullscreenOverlayExited);
    assert!(!app.chat_interaction.show_chat_fullscreen_overlay);
}

#[test]
fn toggle_think_resets_existing_override_to_default_state() {
    let (mut app, _) = crate::app::App::new();
    app.chat_view.chat = vec![chat_entry(ChatRole::Assistant, "reasoning")];
    app.chat_view.chat_auto_scroll = false;
    let key = 11;
    app.chat_view.chat_think_collapsed.insert(key);

    let _ = super::update(&mut app, ChatMessage::ToggleThink(0, 11, true));

    assert!(!app.chat_view.chat_think_collapsed.contains(&key));
    assert!(!app.chat_view.chat_think_expanded.contains(&key));
}

#[test]
fn tool_file_hover_messages_set_and_clear_path() {
    let (mut app, _) = crate::app::App::new();

    let _ = super::update(&mut app, ChatMessage::ToolFileHover("src/lib.rs".to_string()));
    assert_eq!(app.chat_interaction.chat_tool_file_hovered.as_deref(), Some("src/lib.rs"));

    let _ = super::update(&mut app, ChatMessage::ToolFileHoverLeave);
    assert_eq!(app.chat_interaction.chat_tool_file_hovered, None);
}

#[test]
fn todo_animation_tick_snaps_both_directions_at_completion_threshold() {
    let (mut app, _) = crate::app::App::new();
    app.todo_state.chat_todo_expanded = false;
    app.todo_state.chat_todo_anim = 0.001;

    let _ = super::update(&mut app, ChatMessage::TodoAnimTick);
    assert_eq!(app.todo_state.chat_todo_anim, 0.0);

    app.todo_state.chat_todo_expanded = true;
    app.todo_state.chat_todo_anim = 0.999;
    let _ = super::update(&mut app, ChatMessage::TodoAnimTick);
    assert_eq!(app.todo_state.chat_todo_anim, 1.0);
}

#[test]
fn unchanged_scroll_geometry_reports_no_viewport_or_offset_change() {
    let (mut app, _) = crate::app::App::new();
    app.chat_view.chat_auto_scroll = false;

    let outcome = super::input::apply_chat_scroll_changed(&mut app, 0.0, 0.0, 0.0);

    assert!(!outcome.viewport_or_offset_changed);
    assert!(outcome.pending_chunk_starts.is_empty());
    assert!(!outcome.measure_visible_messages);
}

#[test]
fn scroll_within_rendered_window_skips_redundant_measurement() {
    let (mut app, _) = crate::app::App::new();
    app.chat_view.chat =
        (0..40).map(|idx| chat_entry(ChatRole::Assistant, &format!("message {idx}"))).collect();
    app.chat_view.chat_virtualizer = ChatVirtualizer::from_estimated_heights(&vec![100.0; app.chat_view.chat.len()]);
    app.chat_view.chat_virtualizer.set_viewport_height(300.0);
    app.chat_view.chat_virtualizer.set_scroll_top_px(1_500.0);
    app.chat_view.chat_auto_scroll = false;

    let max_scroll_top = app.chat_view.chat_virtualizer.max_scroll_top_px();
    let outcome =
        super::input::apply_chat_scroll_changed(&mut app, 1_510.0 / max_scroll_top, 1_510.0, 300.0);

    assert!(outcome.viewport_or_offset_changed);
    assert!(!outcome.measure_visible_messages);
}

#[test]
fn scroll_across_rendered_window_boundary_requests_measurement() {
    let (mut app, _) = crate::app::App::new();
    app.chat_view.chat =
        (0..40).map(|idx| chat_entry(ChatRole::Assistant, &format!("message {idx}"))).collect();
    app.chat_view.chat_virtualizer = ChatVirtualizer::from_estimated_heights(&vec![100.0; app.chat_view.chat.len()]);
    app.chat_view.chat_virtualizer.set_viewport_height(300.0);
    app.chat_view.chat_auto_scroll = false;

    let max_scroll_top = app.chat_view.chat_virtualizer.max_scroll_top_px();
    let outcome =
        super::input::apply_chat_scroll_changed(&mut app, 1_200.0 / max_scroll_top, 1_200.0, 300.0);

    assert!(outcome.measure_visible_messages);
}

#[test]
fn scroll_autoscroll_threshold_is_relaxed_during_hold_window() {
    let (mut held_app, _) = crate::app::App::new();
    held_app.chat_view.chat_auto_scroll = true;
    held_app.chat_interaction.chat_autoscroll_hold_until_ms = u64::MAX;

    let _ = super::input::apply_chat_scroll_changed(&mut held_app, 0.85, 0.0, 100.0);
    assert!(held_app.chat_view.chat_auto_scroll);

    let (mut regular_app, _) = crate::app::App::new();
    regular_app.chat_view.chat_auto_scroll = true;
    regular_app.chat_interaction.chat_autoscroll_hold_until_ms = 0;

    let _ = super::input::apply_chat_scroll_changed(&mut regular_app, 0.85, 0.0, 100.0);
    assert!(!regular_app.chat_view.chat_auto_scroll);
}

#[test]
fn manual_scroll_requires_tail_threshold_to_resume_autoscroll() {
    let (mut app, _) = crate::app::App::new();
    app.chat_view.chat =
        (0..40).map(|idx| chat_entry(ChatRole::Assistant, &format!("message {idx}"))).collect();
    app.chat_view.chat_virtualizer = ChatVirtualizer::from_estimated_heights(&[100.0; 40]);
    app.chat_view.chat_virtualizer.set_viewport_height(300.0);
    app.chat_view.chat_auto_scroll = false;
    let max_scroll = app.chat_view.chat_virtualizer.max_scroll_top_px();

    let _ = super::input::apply_chat_scroll_changed(&mut app, 0.974, max_scroll * 0.974, 300.0);
    assert!(!app.chat_view.chat_auto_scroll);

    let _ = super::input::apply_chat_scroll_changed(&mut app, 0.975, max_scroll * 0.975, 300.0);
    assert!(app.chat_view.chat_auto_scroll);
}

#[test]
fn matching_scroll_callback_preserves_turn_focus() {
    let (mut app, _) = crate::app::App::new();
    app.chat_view.chat = vec![
        chat_entry(ChatRole::Assistant, "history"),
        chat_entry(ChatRole::User, "question"),
        chat_entry(ChatRole::Assistant, ""),
    ];
    app.chat_view.chat_virtualizer = ChatVirtualizer::from_estimated_heights(&[120.0, 100.0, 0.0]);
    app.chat_view.chat_virtualizer.set_viewport_height(300.0);
    app.chat_view.chat_virtualizer.focus_turn_on_user(1);
    app.chat_view.chat_auto_scroll = false;
    let expected_relative_y = app.chat_view.chat_virtualizer.relative_y();
    let expected_absolute_y = app.chat_view.chat_virtualizer.scroll_top_px();

    let _ = super::input::apply_chat_scroll_changed(
        &mut app,
        expected_relative_y,
        expected_absolute_y,
        300.0,
    );

    assert_eq!(app.chat_view.chat_virtualizer.turn_focus_user_index(), Some(1));
}

#[test]
fn first_turn_follows_rendered_overflow_before_height_estimates_catch_up() {
    let (mut app, _) = crate::app::App::new();
    app.chat_view.chat = vec![
        chat_entry(ChatRole::User, "question"),
        chat_entry(ChatRole::Assistant, "answer"),
    ];
    app.chat_view.chat_virtualizer = ChatVirtualizer::from_estimated_heights(&[100.0, 120.0]);
    assert!(super::focus_chat_on_turn(&mut app, 0));

    let _ = super::input::update(
        &mut app,
        ChatMessage::ScrollChanged { offset_y: 0.0, absolute_offset_y: 0.0, viewport_h: 300.0 },
    );

    assert!(app.chat_view.chat_auto_scroll);
    assert_eq!(app.chat_view.chat_virtualizer.turn_focus_user_index(), None);
    assert_eq!(app.chat_view.chat_virtualizer.scroll_mode(), ChatScrollMode::TailSticky);
}

#[test]
fn stale_tail_relative_callback_preserves_turn_focus_after_stream_growth() {
    let (mut app, _) = crate::app::App::new();
    app.chat_view.chat = vec![
        chat_entry(ChatRole::Assistant, "history"),
        chat_entry(ChatRole::User, "question"),
        chat_entry(ChatRole::Assistant, "answer"),
    ];
    app.chat_view.chat_virtualizer = ChatVirtualizer::from_estimated_heights(&[600.0, 100.0, 0.0]);
    app.chat_view.chat_virtualizer.set_viewport_height(300.0);
    app.chat_view.chat_virtualizer.focus_turn_on_user(1);
    app.chat_view.chat_auto_scroll = false;
    let anchored_top = app.chat_view.chat_virtualizer.scroll_top_px();

    app.chat_view.chat_virtualizer.apply_measured_height(2, 500.0);
    assert!(app.chat_view.chat_virtualizer.relative_y() < 1.0);

    let _ = super::input::apply_chat_scroll_changed(&mut app, 1.0, anchored_top, 300.0);

    assert_eq!(app.chat_view.chat_virtualizer.turn_focus_user_index(), Some(1));
    assert!(!app.chat_view.chat_auto_scroll);
    assert_eq!(app.chat_view.chat_virtualizer.scroll_top_px(), anchored_top);
}

#[test]
fn manual_scroll_and_explicit_navigation_release_turn_focus() {
    let (mut app, _) = crate::app::App::new();
    app.chat_view.chat = vec![
        chat_entry(ChatRole::Assistant, "history"),
        chat_entry(ChatRole::User, "question"),
        chat_entry(ChatRole::Assistant, ""),
    ];
    app.chat_view.chat_virtualizer = ChatVirtualizer::from_estimated_heights(&[120.0, 100.0, 0.0]);
    app.chat_view.chat_virtualizer.set_viewport_height(300.0);
    app.chat_view.chat_virtualizer.focus_turn_on_user(1);
    app.chat_view.chat_auto_scroll = false;

    let manual_absolute_y = app.chat_view.chat_virtualizer.max_scroll_top_px() * 0.5;
    let _ = super::input::update(
        &mut app,
        ChatMessage::ScrollChanged {
            offset_y: 0.5,
            absolute_offset_y: manual_absolute_y,
            viewport_h: 300.0,
        },
    );

    assert!(!app.chat_view.chat_auto_scroll);
    assert_eq!(app.chat_view.chat_virtualizer.turn_focus_user_index(), None);

    app.chat_view.chat_virtualizer.focus_turn_on_user(1);
    let _task = super::scroll_chat_to_bottom_task(&mut app);

    assert_eq!(app.chat_view.chat_virtualizer.turn_focus_user_index(), None);
}

#[test]
fn message_measurements_ignore_empty_invalid_and_out_of_range_values() {
    let (mut app, _) = crate::app::App::new();
    app.chat_view.chat = vec![chat_entry(ChatRole::Assistant, "answer")];
    app.chat_view.chat_virtualizer = ChatVirtualizer::from_estimated_heights(&[80.0]);

    assert!(!super::input::apply_chat_message_measurements(&mut app, Vec::new()));
    assert!(!super::input::apply_chat_message_measurements(
        &mut app,
        vec![
            ChatMessageMeasurement { message_idx: 0, y: 0.0, height: f32::NAN, target: None },
            ChatMessageMeasurement { message_idx: 1, y: 0.0, height: 120.0, target: None },
        ],
    ));
    assert!(app.chat_view.chat_message_measured_heights.is_empty());
}

#[test]
fn message_measurements_clamp_negative_height_and_sync_virtualizer_length() {
    let (mut app, _) = crate::app::App::new();
    app.chat_view.chat =
        vec![chat_entry(ChatRole::User, "question"), chat_entry(ChatRole::Assistant, "answer")];
    assert_eq!(app.chat_view.chat_virtualizer.len(), 0);

    let changed = super::input::apply_chat_message_measurements(
        &mut app,
        vec![ChatMessageMeasurement { message_idx: 1, y: 0.0, height: -12.0, target: None }],
    );

    assert!(changed);
    assert_eq!(app.chat_view.chat_virtualizer.len(), app.chat_view.chat.len());
    assert_eq!(app.chat_view.chat_message_measured_heights.get(&1), Some(&0.0));
}

#[test]
fn message_measurements_ignore_epsilon_changes_and_apply_larger_updates() {
    let (mut app, _) = crate::app::App::new();
    app.chat_view.chat = vec![chat_entry(ChatRole::Assistant, "answer")];
    app.chat_view.chat_virtualizer = ChatVirtualizer::from_estimated_heights(&[80.0]);

    assert!(!super::input::apply_chat_message_measurements(
        &mut app,
        vec![ChatMessageMeasurement { message_idx: 0, y: 0.0, height: 80.5, target: None }],
    ));
    assert!(app.chat_view.chat_message_measured_heights.is_empty());

    assert!(super::input::apply_chat_message_measurements(
        &mut app,
        vec![ChatMessageMeasurement { message_idx: 0, y: 0.0, height: 82.0, target: None }],
    ));
    assert_eq!(app.chat_view.chat_message_measured_heights.get(&0), Some(&82.0));

    assert!(!super::input::apply_chat_message_measurements(
        &mut app,
        vec![ChatMessageMeasurement { message_idx: 0, y: 0.0, height: 82.0, target: None }],
    ));
}

#[test]
fn visible_message_measurements_message_updates_virtualizer_when_height_changes() {
    let (mut app, _) = crate::app::App::new();
    app.chat_view.chat = vec![chat_entry(ChatRole::Assistant, "answer")];
    app.chat_view.chat_virtualizer = ChatVirtualizer::from_estimated_heights(&[80.0]);

    let _ = super::update(&mut app, ChatMessage::VisibleMessageMeasurements(Vec::new()));
    assert!(app.chat_view.chat_message_measured_heights.is_empty());

    let task = super::input::update(
        &mut app,
        ChatMessage::VisibleMessageMeasurements(vec![ChatMessageMeasurement {
            message_idx: 0,
            y: 0.0,
            height: 104.0,
            target: None,
        }]),
    );

    assert_eq!(app.chat_view.chat_message_measured_heights.get(&0), Some(&104.0));
    assert_eq!(task.units(), 0, "the rendered range did not gain any rows");
}

#[test]
fn chat_measurement_rejects_stale_revision() {
    use crate::app::session::chat_timeline::{
        ChatEntryRevision, ChatTimelineEntry, PagedChatTimeline, TimelinePage,
    };
    let (mut app, _) = crate::app::App::new();
    let message = chat_entry(ChatRole::Assistant, "answer");
    let mut timeline = PagedChatTimeline::new("session-a", 4);
    timeline.merge_initial_page(TimelinePage {
        entries: vec![ChatTimelineEntry::persisted(
            "session-a",
            1,
            Some("m1".to_owned()),
            ChatEntryRevision::INITIAL,
            message.clone(),
        )],
        before_cursor: None,
        after_cursor: None,
        total_count: 1,
    });
    let mut stale = timeline.target_at(0).unwrap();
    stale.revision = stale.revision.next();
    app.chat_view.chat = vec![message];
    app.chat_view.chat_virtualizer = ChatVirtualizer::from_estimated_heights(&[80.0]);
    app.session_state.paged_chat_timeline = Some(timeline);
    assert!(!super::input::apply_chat_message_measurements(
        &mut app,
        vec![ChatMessageMeasurement { message_idx: 0, y: 0.0, height: 120.0, target: Some(stale) }],
    ));
    assert!(app.chat_view.chat_message_measured_heights.is_empty());
}

#[test]
fn typing_during_request_does_not_clone_runtime_or_prepare_transcript_chunks() {
    use crate::app::components::chat_panel::performance;
    use iced::widget::text_editor;
    let mut app = crate::app::App::new().0;
    app.session_state.active_session_id = Some("typing".into());
    app.chat_view.chat =
        (0..80).map(|_| chat_entry(ChatRole::Assistant, &"长回复内容".repeat(500))).collect();
    app.rebuild_chat_message_estimated_heights();
    let runtime = app.current_session_runtime_mut();
    runtime.request_lifecycle.is_requesting = true;
    runtime.pending_stream_delta = "生成中的长缓冲".repeat(10_000);
    performance::reset();
    let input = "生成过程中连续输入中文，保持动画和滚动";
    for character in input.chars() {
        let event = ChatMessage::InputEditorAction(text_editor::Action::Edit(
            text_editor::Edit::Insert(character),
        ));
        app.prepare_session_ui_projection(&Message::Chat(Box::new(event.clone())));
        let _ = super::update(&mut app, event);
        app.prepare_session_ui_projection(&Message::Chat(Box::new(ChatMessage::SubmitTick)));
        let _ = super::update(&mut app, ChatMessage::SubmitTick);
    }
    assert_eq!(app.current_session_runtime_ref().unwrap().input_editor.text(), input);
    assert_eq!(performance::snapshot().runtime_clones, 0);
    assert!(app.chat_view.active_session_view_state.preparing_chat_ui_chunks.is_empty());
    assert!(app.chat_view.chat_render_cache.is_empty());
    assert_eq!(app.chat_view.chat.len(), 80);
    assert_eq!(
        app.session_state.session_runtime_states["typing"].pending_stream_delta,
        "生成中的长缓冲".repeat(10_000)
    );
}

#[test]
fn upward_scroll_near_tail_cancels_stream_follow_and_pending_followups() {
    for hold_until in [0, u64::MAX] {
        let (mut app, _) = crate::app::App::new();
        app.chat_view.chat =
            (0..40).map(|idx| chat_entry(ChatRole::Assistant, &format!("message {idx}"))).collect();
        app.chat_view.chat_virtualizer = ChatVirtualizer::from_estimated_heights(&[100.0; 40]);
        app.chat_view.chat_virtualizer.set_viewport_height(300.0);
        app.chat_view.chat_virtualizer.snap_to_tail();
        app.chat_view.chat_auto_scroll = true;
        app.chat_interaction.chat_autoscroll_hold_until_ms = hold_until;
        let generation = app.chat_interaction.chat_autoscroll_generation;
        let max_scroll = app.chat_view.chat_virtualizer.max_scroll_top_px();
        let offset = max_scroll - 20.0;

        let _ =
            super::input::apply_chat_scroll_changed(&mut app, offset / max_scroll, offset, 300.0);

        assert!(!app.chat_view.chat_auto_scroll);
        assert_ne!(app.chat_interaction.chat_autoscroll_generation, generation);
        assert!((app.chat_view.chat_virtualizer.scroll_top_px() - offset).abs() < 0.01);
        assert!(super::throttled_stream_autoscroll_task(&mut app).is_none());

        let _ =
            super::input::apply_chat_scroll_changed(&mut app, offset / max_scroll, offset, 300.0);
        assert!(!app.chat_view.chat_auto_scroll);

        let offset = max_scroll - 10.0;
        let _ =
            super::input::apply_chat_scroll_changed(&mut app, offset / max_scroll, offset, 300.0);
        assert!(app.chat_view.chat_auto_scroll);
    }
}

#[test]
fn session_entry_recommendations_close_for_other_input_menus() {
    let mut app = crate::app::App::new().0;
    let _ = super::update(&mut app, ChatMessage::RecommendedPromptMenuChanged(true));
    assert!(app.session_state.input_popovers.recommended_prompt);
    let _ = super::update(
        &mut app,
        ChatMessage::QuickMessageGroupChanged(Some(config_ui::QuickMessageGroup::Git)),
    );
    assert!(!app.session_state.input_popovers.recommended_prompt);
    let _ = super::update(&mut app, ChatMessage::RecommendedPromptMenuChanged(true));
    assert!(app.session_state.input_popovers.quick_message_group.is_none());
    let _ = super::update(&mut app, ChatMessage::ToggleShijuSkillMenu);
    assert!(!app.session_state.input_popovers.recommended_prompt);
    let _ = super::update(&mut app, ChatMessage::RecommendedPromptMenuChanged(true));
    assert!(!app.session_state.input_popovers.shiju_skill);
    let _ = super::update(&mut app, ChatMessage::RecommendedPromptMenuChanged(false));
    assert!(!app.session_state.input_popovers.recommended_prompt);
    let _ = super::update(&mut app, ChatMessage::RecommendedPromptMenuChanged(true));
    let _ = super::update(&mut app, ChatMessage::SessionAgentSelected(None));
    assert!(!app.session_state.input_popovers.recommended_prompt);
}

#[test]
fn user_message_toggle_preserves_source_and_invalidates_height() {
    let (mut app, _) = crate::app::App::new();
    let source = "中文长消息\n".repeat(30);
    app.chat_view.chat.push(chat_entry(ChatRole::User, &source));
    app.chat_view.chat.push(chat_entry(ChatRole::Assistant, "answer"));
    app.chat_view.chat_message_measured_heights.insert(0, 200.0);
    let _ = super::update(&mut app, ChatMessage::ToggleUserMessage(0));
    assert!(app.chat_view.chat_message_expanded.contains(&0));
    assert!(!app.chat_view.chat_message_measured_heights.contains_key(&0));
    assert_eq!(app.chat_view.chat[0].content, source);
    let _ = super::update(&mut app, ChatMessage::ToggleUserMessage(0));
    assert!(!app.chat_view.chat_message_expanded.contains(&0));
    let _ = super::update(&mut app, ChatMessage::ToggleUserMessage(1));
    let _ = super::update(&mut app, ChatMessage::ToggleUserMessage(99));
    assert!(app.chat_view.chat_message_expanded.is_empty());
}

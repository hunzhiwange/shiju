use super::*;
use crate::app::message::preview;
use crate::app::state::ToastKind;

fn app() -> App {
    App::new().0
}

fn preview_tab(path: &str, content: &str) -> PreviewTab {
    PreviewTab {
        path: path.to_string(),
        standalone_project_root: None,
        title: std::path::Path::new(path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(path)
            .to_string(),
        content: content.to_string(),
        is_dirty: false,
        truncated: false,
        read_only: false,
        auto_save_revision: 0,
        editor: crate::app::components::editor::Editor::new(content, "txt"),
        scroll_id: iced::widget::Id::unique(),
        #[cfg(not(target_arch = "wasm32"))]
        lsp_server_key: None,
        #[cfg(not(target_arch = "wasm32"))]
        lsp_uri: None,
        #[cfg(not(target_arch = "wasm32"))]
        lsp_language_id: None,
    }
}

fn has_scheduled_action(task: Task<Message>) -> bool {
    task.units() > 0
}

async fn collect_task_messages(task: Task<Message>) -> Vec<Message> {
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
fn task_file_link_uses_its_own_project_and_opens_the_source_location() {
    let mut app = app();
    app.navigation_tabs.screen = Screen::TaskBoard;
    app.navigation_tabs.project_path = Some("/other".into());
    let _ = preview::update(
        &mut app,
        PreviewMessage::ProjectLink { root: "/repo".into(), url: "src/main.go:12:4".into() },
    );
    assert_eq!(app.navigation_tabs.screen, Screen::Preview);
    assert_eq!(app.navigation_tabs.active_preview_path.as_deref(), Some("/repo/src/main.go"));
    assert_eq!(app.preview_state.pending_preview_goto, Some(("/repo/src/main.go".into(), 11, 3)));
    assert_eq!(active_document(&app).unwrap().standalone_project_root.as_deref(), Some("/repo"));
}

#[test]
fn markdown_link_opens_sibling_and_resolves_encoded_path_with_line_number() {
    let mut app = app();
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some("/repo".into());
    let source = "/repo/docs/2026-12-08-整体方案.md";
    let sibling = "2026-12-08-技术细节方案.md";
    app.navigation_tabs.preview_tabs.push(preview_tab(source, ""));
    app.navigation_tabs.active_preview_path = Some(source.into());

    let _ = preview::update(&mut app, PreviewMessage::DocumentLink(sibling.into()));
    assert_eq!(app.navigation_tabs.active_preview_path, Some(format!("/repo/docs/{sibling}")));
    assert_eq!(app.navigation_tabs.preview_tabs.len(), 2);
    assert!(app.preview_state.pending_preview_goto.is_none());

    let _ = preview::update(
        &mut app,
        PreviewMessage::DocumentLink("../实施/Data%20接口.md#L5".into()),
    );
    assert_eq!(app.navigation_tabs.active_preview_path.as_deref(), Some("/repo/实施/Data 接口.md"));
    assert_eq!(app.preview_state.pending_preview_goto, Some(("/repo/实施/Data 接口.md".into(), 4, 0)));
}

#[tokio::test(flavor = "multi_thread")]
async fn markdown_link_keeps_web_urls_intact_and_blocks_encoded_traversal() {
    let mut app = app();
    let url = "https://example.com/docs?a=1#L10";
    let task = preview::update(&mut app, PreviewMessage::DocumentLink(url.into()));
    assert!(matches!(
        collect_task_messages(task).await.as_slice(),
        [Message::View(__inner)] if matches!(__inner.as_ref(), ViewMessage::OpenUrlExternal(target) if target == url)));

    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some("/repo".into());
    app.navigation_tabs.preview_tabs.push(preview_tab("/repo/README.md", ""));
    app.navigation_tabs.active_preview_path = Some("/repo/README.md".into());
    let _ = preview::update(&mut app, PreviewMessage::DocumentLink("%2E%2E/private.md".into()));
    assert_eq!(app.navigation_tabs.preview_tabs.len(), 1);
    assert_eq!(app.navigation_tabs.active_preview_path.as_deref(), Some("/repo/README.md"));
}

#[test]
fn open_existing_tab_focuses_preview_and_preserves_single_tab() {
    let mut app = app();
    app.navigation_mode.workspace_mode = crate::app::state::WorkspaceMode::Code;
    app.navigation_workspace.code_resources_hidden = true;
    app.navigation_tabs.preview_tabs.push(preview_tab("/tmp/a.txt", "a"));
    app.file_manager.show_file_manager = true;
    app.file_manager.file_manager_show_changes = false;
    app.navigation_tabs.screen = Screen::Project;

    let task = update(&mut app, PreviewMessage::Open("/tmp/a.txt".to_string()));

    assert_eq!(app.navigation_tabs.preview_tabs.len(), 1);
    assert_eq!(app.navigation_tabs.active_preview_path.as_deref(), Some("/tmp/a.txt"));
    assert!(matches!(app.focus_area, FocusArea::Preview));
    assert!(crate::app::views::project::work_resources::preview_visible(&app));
    assert!(!has_scheduled_action(task));
}

#[test]
fn opening_multiple_files_outside_project_shares_one_editor_tab() {
    let mut app = app();
    app.navigation_tabs.preview_tabs.push(preview_tab("/tmp/a.txt", "a"));
    app.file_manager.show_file_manager = true;
    app.file_manager.file_manager_show_changes = false;
    app.navigation_tabs.screen = Screen::Home;

    let _ = update(&mut app, PreviewMessage::Open("/tmp/a.txt".to_string()));
    let _ = update(&mut app, PreviewMessage::Open("/tmp/a.txt".to_string()));
    let _ = update(&mut app, PreviewMessage::Open("/tmp/b.txt".to_string()));

    let preview_tabs =
        app.navigation_tabs.open_tabs.iter().filter(|tab| tab.screen == Screen::Preview).collect::<Vec<_>>();
    assert_eq!(preview_tabs.len(), 1);
    assert_eq!(preview_tabs[0].title, "文件编辑器");
    assert_eq!(app.navigation_tabs.active_tab_id.as_deref(), Some(EDITOR_TAB_ID));
    assert_eq!(app.navigation_tabs.active_preview_path.as_deref(), Some("/tmp/b.txt"));
    assert_eq!(app.navigation_tabs.preview_tabs.len(), 2);
    assert_eq!(app.navigation_tabs.screen, Screen::Preview);
}

#[test]
fn opening_project_file_in_standalone_preserves_project_tabs_and_file_tree() {
    let mut app = app();
    let project = "/workspace/project";
    let path = "src/lib.rs";
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some(project.into());
    app.navigation_tabs.preview_tabs.push(preview_tab(path, "fn main() {}"));
    app.navigation_tabs.active_preview_path = Some(path.into());
    app.file_manager.file_manager_show_changes = true;

    let _ = crate::app::message::preview::update(&mut app, PreviewMessage::OpenStandalone);

    assert_eq!(app.navigation_tabs.screen, Screen::Preview);
    assert_eq!(app.navigation_tabs.active_tab_id.as_deref(), Some(EDITOR_TAB_ID));
    assert_eq!(
        app.navigation_tabs.active_preview_path.as_deref(),
        Some("/workspace/project/src/lib.rs"),
    );
    assert!(app.file_manager.file_manager_show_changes);
    assert_eq!(app.navigation_tabs.preview_tabs[0].standalone_project_root.as_deref(), Some(project));
    app.navigation_tabs.switch_preview_project(Some(project.into()));
    assert_eq!(app.navigation_tabs.active_preview_path.as_deref(), Some(path));
    assert_eq!(app.navigation_tabs.preview_tabs[0].editor.content(), "fn main() {}");
}

#[tokio::test]
async fn copies_the_clicked_tab_path_in_project_and_standalone_editors() {
    use iced_runtime::futures::futures::StreamExt;

    let mut app = app();
    let project = std::env::temp_dir().join("shiju-preview-path-test");
    let path = "src/含 空格.rs";
    let absolute_path = project.join(path).to_string_lossy().into_owned();
    let project = project.to_string_lossy().into_owned();
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some(project);
    app.navigation_tabs.preview_tabs.push(preview_tab(path, ""));
    app.navigation_tabs.preview_tabs.push(preview_tab("src/active.rs", ""));
    app.navigation_tabs.active_preview_path = Some("src/active.rs".into());

    for (action, expected) in [
        (TabFileAction::CopyPath, absolute_path.as_str()),
        (TabFileAction::CopyRelativePath, path),
    ] {
        app.navigation_tabs.preview_tab_menu_path = Some(path.to_owned());
        app.navigation_tabs.preview_tab_menu_pos = Some(iced::Point::new(4.0, 8.0));
        let task = crate::app::message::preview::update(
            &mut app,
            PreviewMessage::TabMenuFileAction { path: path.to_owned(), action },
        );
        let mut actions = iced_runtime::task::into_stream(task).expect("clipboard task");
        assert!(matches!(
            actions.next().await,
            Some(iced_runtime::Action::Clipboard(iced_runtime::clipboard::Action::Write {
                contents, ..
            })) if contents == expected
        ));
        assert!(app.navigation_tabs.preview_tab_menu_path.is_none());
        assert!(app.navigation_tabs.preview_tab_menu_pos.is_none());
        assert_eq!(app.navigation_tabs.active_preview_path.as_deref(), Some("src/active.rs"));
    }

    app.navigation_tabs.active_preview_path = Some(path.into());
    let _ = crate::app::message::preview::update(&mut app, PreviewMessage::OpenStandalone);
    let task = crate::app::message::preview::update(
        &mut app,
        PreviewMessage::TabMenuFileAction { path: absolute_path, action: TabFileAction::CopyRelativePath },
    );
    let mut actions = iced_runtime::task::into_stream(task).expect("clipboard task");
    assert!(matches!(
        actions.next().await,
        Some(iced_runtime::Action::Clipboard(iced_runtime::clipboard::Action::Write {
            contents, ..
        })) if contents == path
    ));
}

#[tokio::test]
async fn reveal_tab_in_finder_uses_the_clicked_files_full_path() {
    let mut app = app();
    let project = std::env::temp_dir().join("shiju-preview-finder-test");
    let path = "src/含 空格.rs";
    let absolute = project.join(path).to_string_lossy().into_owned();
    app.navigation_tabs.project_path = Some(project.to_string_lossy().into_owned());
    app.navigation_tabs.preview_tabs.push(preview_tab(path, ""));
    app.navigation_tabs.active_preview_path = Some("src/active.rs".into());
    app.navigation_tabs.preview_tab_menu_path = Some(path.into());

    let task = crate::app::message::preview::update(
        &mut app,
        PreviewMessage::TabMenuFileAction { path: path.into(), action: TabFileAction::RevealInFinder },
    );

    assert!(matches!(
        collect_task_messages(task).await.as_slice(),
        [Message::View(__inner)] if matches!(__inner.as_ref(), ViewMessage::OpenPathInFinder(target) if target == &absolute)));
    assert!(app.navigation_tabs.preview_tab_menu_path.is_none());
}

#[test]
fn reveal_tab_in_file_tree_opens_and_selects_the_nested_file() {
    let mut app = app();
    let project = std::env::temp_dir().join("shiju-preview-tree-test");
    let path = "src/ui/含 空格.rs";
    let target = project.join(path).to_string_lossy().into_owned();
    let project = project.to_string_lossy().into_owned();
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some(project.clone());
    app.navigation_mode.workspace_mode = WorkspaceMode::Work;
    app.navigation_workspace.work_show_file_manager = false;
    app.file_manager.file_manager_show_changes = true;
    app.file_tree_interaction.collapsed_project_roots.insert(project.clone());
    app.set_file_index(&project, vec![target.clone()]);
    app.navigation_tabs.preview_tabs.push(preview_tab(path, ""));
    app.navigation_tabs.active_preview_path = Some("src/active.rs".into());

    let task = crate::app::message::preview::update(
        &mut app,
        PreviewMessage::TabMenuFileAction { path: path.into(), action: TabFileAction::RevealInFileTree },
    );

    assert!(app.navigation_workspace.work_show_file_manager);
    assert!(!app.file_manager.file_manager_show_changes);
    assert!(app.is_file_tree_dir_expanded("src"));
    assert!(app.is_file_tree_dir_expanded("src/ui"));
    assert!(app.file_tree_interaction.file_tree_selection.contains(&project, &target));
    assert_eq!(app.navigation_tabs.active_preview_path.as_deref(), Some("src/active.rs"));
    assert!(has_scheduled_action(task));
}

#[test]
fn open_new_instant_preview_creates_tab_and_only_schedules_preferences_save() {
    let mut app = app();
    app.navigation_mode.workspace_mode = crate::app::state::WorkspaceMode::Code;
    app.navigation_tabs.screen = Screen::Project;
    app.file_manager.show_file_manager = false;
    app.file_manager.file_manager_show_changes = true;

    let task = update(&mut app, PreviewMessage::Open("/tmp/image.png".to_string()));

    assert_eq!(app.navigation_tabs.preview_tabs.len(), 1);
    assert_eq!(app.navigation_tabs.preview_tabs[0].path, "/tmp/image.png");
    assert_eq!(app.navigation_tabs.preview_tabs[0].title, "image.png");
    assert_eq!(app.navigation_tabs.active_preview_path.as_deref(), Some("/tmp/image.png"));
    assert!(app.file_manager.show_file_manager);
    assert!(!app.file_manager.file_manager_show_changes);
    assert!(app.navigation_panels.show_diff);
    assert_eq!(task.units(), 1);
}

#[test]
fn open_new_text_preview_sets_loading_content_and_schedules_gateway_read() {
    let mut app = app();
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_tabs.project_path = Some("/workspace/project".to_string());

    let task = update(&mut app, PreviewMessage::Open("src/lib.rs".to_string()));

    assert_eq!(app.navigation_tabs.preview_tabs.len(), 1);
    assert_eq!(app.navigation_tabs.preview_tabs[0].content, "加载中…");
    assert!(!app.navigation_tabs.preview_tabs[0].truncated);
    assert_eq!(app.navigation_tabs.active_preview_path.as_deref(), Some("src/lib.rs"));
    assert!(has_scheduled_action(task));
}

#[tokio::test(flavor = "multi_thread")]
async fn open_file_in_work_mode_reveals_workspace_files() {
    let mut app = app();
    app.navigation_tabs.screen = Screen::Project;
    app.navigation_mode.workspace_mode = crate::app::state::WorkspaceMode::Work;
    app.navigation_workspace.work_resources_visible = false;
    app.navigation_workspace.work_resource_mode = crate::app::state::WorkResourceMode::Browser;
    app.navigation_workspace.work_chat_fullscreen = true;
    app.navigation_workspace.work_chat_half_fullscreen = true;

    let task = update(&mut app, PreviewMessage::Open("/tmp/image.png".to_string()));

    assert!(app.navigation_workspace.work_resources_visible);
    assert_eq!(app.navigation_workspace.work_resource_mode, crate::app::state::WorkResourceMode::WorkspaceFiles);
    assert!(!app.navigation_workspace.work_chat_fullscreen);
    assert!(!app.navigation_workspace.work_chat_half_fullscreen);
    assert!(collect_task_messages(task).await.iter().any(|message| {
        matches!(
            message,
            Message::View(__inner)
         if matches!(__inner.as_ref(), ViewMessage::WorkResourceModeSelected(WorkResourceMode::WorkspaceFiles)))
    }));

    desktop_navigation::panel::work_workspace::update(
        &mut app.navigation_workspace,
        desktop_navigation::panel::work_workspace::Message::ToggleWorkspacePanel,
    );
    assert!(!app.navigation_workspace.resources_showing());
    let _task = update(&mut app, PreviewMessage::Open("/tmp/another.png".to_string()));
    assert!(crate::app::views::project::work_resources::preview_visible(&app));
}

#[test]
fn select_empty_path_clears_active_preview() {
    let mut app = app();
    app.navigation_tabs.active_preview_path = Some("/tmp/a.txt".to_string());

    let task = update(&mut app, PreviewMessage::Select(String::new()));

    assert!(app.navigation_tabs.active_preview_path.is_none());
    assert!(!has_scheduled_action(task));
}

#[test]
fn select_path_sets_active_preview_and_focus() {
    let mut app = app();

    let task = update(&mut app, PreviewMessage::Select("/tmp/a.txt".to_string()));

    assert_eq!(app.navigation_tabs.active_preview_path.as_deref(), Some("/tmp/a.txt"));
    assert!(matches!(app.focus_area, FocusArea::Preview));
    assert!(!has_scheduled_action(task));
}

#[test]
fn close_active_preview_selects_last_remaining_tab() {
    let mut app = app();
    app.navigation_tabs.preview_tabs.push(preview_tab("/tmp/a.txt", "a"));
    app.navigation_tabs.preview_tabs.push(preview_tab("/tmp/b.txt", "b"));
    app.navigation_tabs.active_preview_path = Some("/tmp/a.txt".to_string());

    let _ = update(&mut app, PreviewMessage::Close("/tmp/a.txt".to_string()));

    assert_eq!(app.navigation_tabs.preview_tabs.len(), 1);
    assert_eq!(app.navigation_tabs.preview_tabs[0].path, "/tmp/b.txt");
    assert_eq!(app.navigation_tabs.active_preview_path.as_deref(), Some("/tmp/b.txt"));
}

#[test]
fn close_non_active_or_missing_preview_preserves_active_path() {
    let mut app = app();
    app.navigation_tabs.preview_tabs.push(preview_tab("/tmp/a.txt", "a"));
    app.navigation_tabs.preview_tabs.push(preview_tab("/tmp/b.txt", "b"));
    app.navigation_tabs.active_preview_path = Some("/tmp/a.txt".to_string());

    let _ = update(&mut app, PreviewMessage::Close("/tmp/b.txt".to_string()));
    let _ = update(&mut app, PreviewMessage::Close("/tmp/missing.txt".to_string()));

    assert_eq!(
        app.navigation_tabs.preview_tabs.iter().map(|tab| tab.path.as_str()).collect::<Vec<_>>(),
        vec!["/tmp/a.txt"]
    );
    assert_eq!(app.navigation_tabs.active_preview_path.as_deref(), Some("/tmp/a.txt"));
}

#[test]
fn close_only_active_preview_clears_active_path() {
    let mut app = app();
    app.navigation_tabs.preview_tabs.push(preview_tab("/tmp/a.txt", "a"));
    app.navigation_tabs.active_preview_path = Some("/tmp/a.txt".to_string());

    let _ = update(&mut app, PreviewMessage::Close("/tmp/a.txt".to_string()));

    assert!(app.navigation_tabs.preview_tabs.is_empty());
    assert!(app.navigation_tabs.active_preview_path.is_none());
}

#[test]
fn open_loaded_updates_existing_tab_but_ignores_missing_path() {
    let mut app = app();
    app.navigation_tabs.preview_tabs.push(preview_tab("/tmp/a.rs", "old"));

    let _ = update(
        &mut app,
        PreviewMessage::OpenLoaded {
            path: "/tmp/a.rs".to_string(),
            content: "new".to_string(),
            truncated: true,
        },
    );
    let _ = update(
        &mut app,
        PreviewMessage::OpenLoaded {
            path: "/tmp/missing.rs".to_string(),
            content: "ignored".to_string(),
            truncated: false,
        },
    );

    let tab = &app.navigation_tabs.preview_tabs[0];
    assert_eq!(tab.content, "new");
    assert!(!tab.is_dirty);
    assert!(tab.truncated);
    assert_eq!(app.navigation_tabs.preview_tabs.len(), 1);
}

#[test]
fn open_loaded_matching_pending_target_clears_navigation_and_schedules_goto() {
    let mut app = app();
    app.navigation_tabs.preview_tabs.push(preview_tab("/tmp/a.txt", "old"));
    app.preview_state.pending_preview_goto = Some(("/tmp/a.txt".to_string(), 4, 7));
    app.preview_state.preview_trace_navigating = true;

    let task = update(
        &mut app,
        PreviewMessage::OpenLoaded {
            path: "/tmp/a.txt".to_string(),
            content: "new".to_string(),
            truncated: false,
        },
    );

    assert!(app.preview_state.pending_preview_goto.is_none());
    assert!(!app.preview_state.preview_trace_navigating);
    assert!(has_scheduled_action(task));
}

#[test]
fn save_file_schedules_io_for_active_dirty_tab() {
    let mut app = app();
    let mut tab = preview_tab("/tmp/a.txt", "a");
    tab.is_dirty = true;
    app.navigation_tabs.active_preview_path = Some(tab.path.clone());
    app.navigation_tabs.preview_tabs.push(tab);

    assert!(has_scheduled_action(update(&mut app, PreviewMessage::SaveFile)));

    app.navigation_tabs.active_preview_path = None;
    assert!(!has_scheduled_action(update(&mut app, PreviewMessage::SaveFile)));
}

#[test]
fn save_file_path_rejects_missing_or_clean_tab_without_io() {
    let mut app = app();
    app.navigation_tabs.preview_tabs.push(preview_tab("/tmp/a.txt", "a"));
    app.preview_state.show_preview_context_menu = true;

    assert!(!has_scheduled_action(update(
        &mut app,
        PreviewMessage::SaveFilePath { path: "/tmp/missing.txt".to_string(), notify: false },
    )));
    assert!(app.preview_state.show_preview_context_menu);

    assert!(!has_scheduled_action(update(
        &mut app,
        PreviewMessage::SaveFilePath { path: "/tmp/a.txt".to_string(), notify: false },
    )));
    assert!(!app.preview_state.show_preview_context_menu);
}

#[test]
fn save_file_path_dirty_tab_schedules_persist_and_closes_context_menu() {
    let mut app = app();
    let mut tab = preview_tab("/tmp/a.txt", "old");
    tab.is_dirty = true;
    app.navigation_tabs.preview_tabs.push(tab);
    app.preview_state.show_preview_context_menu = true;

    let task = update(
        &mut app,
        PreviewMessage::SaveFilePath { path: "/tmp/a.txt".to_string(), notify: true },
    );

    assert!(!app.preview_state.show_preview_context_menu);
    assert!(has_scheduled_action(task));
}

#[test]
fn save_file_finished_success_updates_matching_tab() {
    let mut app = app();
    let mut tab = preview_tab("/tmp/a.txt", "old");
    tab.editor = crate::app::components::editor::Editor::new("saved", "text");
    tab.is_dirty = true;
    app.navigation_tabs.preview_tabs.push(tab);

    let task = update(
        &mut app,
        PreviewMessage::SaveFileFinished {
            path: "/tmp/a.txt".to_string(),
            content: "saved".to_string(),
            notify: false,
            result: Ok(()),
        },
    );

    assert_eq!(app.navigation_tabs.preview_tabs[0].content, "saved");
    assert!(!app.navigation_tabs.preview_tabs[0].is_dirty);
    assert!(!app.navigation_tabs.preview_tabs[0].editor.inner.is_modified());
    assert!(app.toast_state.active_toast.is_none());
    assert!(!has_scheduled_action(task));
}

#[test]
fn save_file_finished_keeps_newer_editor_content_dirty() {
    let mut app = app();
    let mut tab = preview_tab("/tmp/a.txt", "old");
    let _ = tab.editor.inner.update(&iced_code_editor::Message::Enter);
    tab.is_dirty = true;
    app.navigation_tabs.preview_tabs.push(tab);

    let _ = update(
        &mut app,
        PreviewMessage::SaveFileFinished {
            path: "/tmp/a.txt".to_string(),
            content: "old".to_string(),
            notify: false,
            result: Ok(()),
        },
    );

    assert!(app.navigation_tabs.preview_tabs[0].is_dirty);
    assert!(app.navigation_tabs.preview_tabs[0].editor.inner.is_modified());
}

#[test]
fn save_file_finished_reports_success_and_failure_toasts() {
    let mut app = app();

    let _ = update(
        &mut app,
        PreviewMessage::SaveFileFinished {
            path: "/tmp/missing.txt".to_string(),
            content: "saved".to_string(),
            notify: true,
            result: Ok(()),
        },
    );
    let success = app.toast_state.active_toast.as_ref().expect("success should show a toast");
    assert_eq!(success.kind, ToastKind::Success);
    assert_eq!(success.message, "已保存");

    let _ = update(
        &mut app,
        PreviewMessage::SaveFileFinished {
            path: "/tmp/missing.txt".to_string(),
            content: String::new(),
            notify: false,
            result: Err("gateway unavailable".to_string()),
        },
    );
    let failure = app.toast_state.active_toast.as_ref().expect("failure should show a toast");
    assert_eq!(failure.kind, ToastKind::Error);
    assert_eq!(failure.message, "保存失败: gateway unavailable");
}

#[test]
fn auto_save_delay_uses_matching_revision_in_the_originating_project() {
    let mut app = app();
    let mut ids = Vec::new();
    for project in ["/tmp/first", "/tmp/second"] {
        app.navigation_tabs.switch_preview_project(Some(project.into()));
        let mut tab = preview_tab("a.txt", "original");
        tab.editor = crate::app::components::editor::Editor::new(project, "txt");
        tab.is_dirty = true;
        tab.auto_save_revision = 4;
        ids.push(tab.scroll_id.clone());
        app.navigation_tabs.preview_tabs.push(tab);
    }
    app.preview_state.preview_auto_save_mode = PreviewAutoSaveMode::AfterDelay;

    assert!(!has_scheduled_action(auto_save_due(&mut app, Some("/tmp/first"), ids[0].clone(), 3)));
    assert!(!has_scheduled_action(auto_save_due(&mut app, Some("/tmp/second"), ids[0].clone(), 4)));
    assert!(has_scheduled_action(auto_save_due(&mut app, Some("/tmp/first"), ids[0].clone(), 4)));
    assert!(!has_scheduled_action(auto_save_due(&mut app, Some("/tmp/first"), ids[0].clone(), 4)));
    assert!(has_scheduled_action(auto_save_due(&mut app, Some("/tmp/second"), ids[1].clone(), 4)));

    let _ = finish_io(
        &mut app,
        Some("/tmp/first"),
        None,
        PreviewMessage::SaveFileFinished {
            path: "a.txt".into(), content: "/tmp/first".into(), notify: false, result: Ok(()),
        },
    );
    assert!(!app.navigation_tabs.project_preview_tabs["/tmp/first"][0].is_dirty);
    assert!(app.navigation_tabs.preview_tabs[0].is_dirty);
}

#[test]
fn auto_save_delay_rejects_missing_target_without_scheduling_io() {
    let mut app = app();
    app.preview_state.preview_auto_save_mode = PreviewAutoSaveMode::AfterDelay;

    let task = update(
        &mut app,
        PreviewMessage::AutoSaveDelayElapsed { tab_id: iced::widget::Id::unique(), revision: 1 },
    );

    assert!(!has_scheduled_action(task));
}

#[test]
fn auto_save_mode_changed_updates_state_and_returns_save_task() {
    let mut app = app();
    app.preview_state.preview_auto_save_mode = PreviewAutoSaveMode::Off;

    let task =
        update(&mut app, PreviewMessage::AutoSaveModeChanged(PreviewAutoSaveMode::OnFocusChange));

    assert_eq!(app.preview_state.preview_auto_save_mode, PreviewAutoSaveMode::OnFocusChange);
    assert!(has_scheduled_action(task));
}

#[test]
fn switching_preview_tabs_in_focus_mode_saves_the_previous_file() {
    let mut app = app();
    app.navigation_tabs.screen = Screen::Preview;
    app.navigation_tabs.active_preview_path = Some("/tmp/a.txt".into());
    let mut first = preview_tab("/tmp/a.txt", "a");
    first.is_dirty = true;
    app.navigation_tabs.preview_tabs = vec![first, preview_tab("/tmp/b.txt", "b")];
    app.preview_state.preview_auto_save_mode = PreviewAutoSaveMode::OnFocusChange;

    let task = app.update(Message::Preview(Box::new(PreviewMessage::Select("/tmp/b.txt".into()))));
    assert!(has_scheduled_action(task));
    assert_eq!(app.navigation_tabs.active_preview_path.as_deref(), Some("/tmp/b.txt"));
    assert!(!has_scheduled_action(save_for_project(&mut app, None, "/tmp/a.txt".into())));
}

#[test]
fn only_main_window_unfocus_saves_all_parked_and_current_dirty_tabs() {
    let mut app = app();
    let main = iced::window::Id::unique();
    app.main_window_id = Some(main);
    let mut first = preview_tab("/tmp/a.txt", "a");
    first.is_dirty = true;
    app.navigation_tabs.preview_tabs.push(first);
    app.navigation_tabs.switch_preview_project(Some("/tmp/project".into()));
    let mut second = preview_tab("b.txt", "b");
    second.is_dirty = true;
    app.navigation_tabs.preview_tabs.push(second);
    app.preview_state.preview_auto_save_mode = PreviewAutoSaveMode::OnWindowChange;

    assert!(!has_scheduled_action(app.update(Message::View(Box::new(ViewMessage::WindowUnfocused(iced::window::Id::unique()))))));
    assert!(has_scheduled_action(app.update(Message::View(Box::new(ViewMessage::WindowUnfocused(main))))));
    assert!(!has_scheduled_action(save_for_project(&mut app, None, "/tmp/a.txt".into())));
    assert!(!has_scheduled_action(save_for_project(&mut app, Some("/tmp/project"), "b.txt".into())));
}

#[test]
fn path_segment_clicked_lists_directories_first_and_hides_dot_entries() {
    let temp = tempfile::tempdir().expect("temporary preview directory should be created");
    std::fs::create_dir(temp.path().join("z_dir")).expect("directory fixture should be created");
    std::fs::write(temp.path().join("B.txt"), "b").expect("file fixture should be created");
    std::fs::write(temp.path().join("a.txt"), "a").expect("file fixture should be created");
    std::fs::write(temp.path().join(".hidden"), "hidden")
        .expect("hidden fixture should be created");
    let mut app = app();
    app.preview_state.show_preview_context_menu = true;
    app.navigation_tabs.preview_tab_menu_path = Some("old".to_string());

    let _ = update(
        &mut app,
        PreviewMessage::PathSegmentClicked(
            temp.path().to_string_lossy().to_string(),
            Some((12.0, 34.0)),
        ),
    );

    let (root, x, y, items) = app.preview_state.preview_nav_popup.as_ref().expect("popup should be opened");
    assert_eq!(root, &temp.path().to_string_lossy().to_string());
    assert_eq!((*x, *y), (12.0, 34.0));
    assert_eq!(
        items.as_slice(),
        &[("z_dir".to_string(), true), ("a.txt".to_string(), false), ("B.txt".to_string(), false),]
    );
    assert!(!app.preview_state.show_preview_context_menu);
    assert!(app.navigation_tabs.preview_tab_menu_path.is_none());
}

#[test]
fn path_segment_clicked_for_file_lists_parent_at_cursor_position() {
    let temp = tempfile::tempdir().expect("temporary preview directory should be created");
    let file = temp.path().join("a.txt");
    std::fs::write(&file, "a").expect("file fixture should be created");
    let mut app = app();
    app.cursor_position = iced::Point::new(21.0, 43.0);

    let _ = update(
        &mut app,
        PreviewMessage::PathSegmentClicked(file.to_string_lossy().to_string(), None),
    );

    let (root, x, y, items) = app.preview_state.preview_nav_popup.as_ref().expect("popup should be opened");
    assert_eq!(root, &temp.path().to_string_lossy().to_string());
    assert_eq!((*x, *y), (21.0, 43.0));
    assert_eq!(items, &vec![("a.txt".to_string(), false)]);
}

#[test]
fn invalid_path_segment_dismisses_existing_popup_without_opening_another() {
    let mut app = app();
    app.preview_state.preview_nav_popup = Some(("old".to_string(), 1.0, 2.0, Vec::new()));

    let _ = update(
        &mut app,
        PreviewMessage::PathSegmentClicked("/definitely/missing/vw-preview-path".to_string(), None),
    );

    assert!(app.preview_state.preview_nav_popup.is_none());
}

#[test]
fn close_nav_popup_clears_popup() {
    let mut app = app();
    app.preview_state.preview_nav_popup = Some(("/tmp".to_string(), 1.0, 2.0, Vec::new()));

    let _ = update(&mut app, PreviewMessage::CloseNavPopup);

    assert!(app.preview_state.preview_nav_popup.is_none());
}

#[test]
fn tab_right_click_replaces_other_preview_popups() {
    let mut app = app();
    app.preview_state.show_preview_context_menu = true;
    app.preview_state.preview_nav_popup = Some(("/tmp".to_string(), 1.0, 2.0, Vec::new()));

    let _ = update(&mut app, PreviewMessage::TabRightClicked("/tmp/a.txt".to_string(), 10.0, 20.0));

    assert!(!app.preview_state.show_preview_context_menu);
    assert!(app.preview_state.preview_nav_popup.is_none());
    assert_eq!(app.navigation_tabs.preview_tab_menu_path.as_deref(), Some("/tmp/a.txt"));
    assert_eq!(app.navigation_tabs.preview_tab_menu_pos, Some(iced::Point::new(10.0, 20.0)));
}

#[test]
fn tab_menu_close_clears_path_and_position() {
    let mut app = app();
    app.navigation_tabs.preview_tab_menu_path = Some("/tmp/a.txt".to_string());
    app.navigation_tabs.preview_tab_menu_pos = Some(iced::Point::new(1.0, 2.0));

    let _ = update(&mut app, PreviewMessage::TabMenuClose);

    assert!(app.navigation_tabs.preview_tab_menu_path.is_none());
    assert!(app.navigation_tabs.preview_tab_menu_pos.is_none());
}

#[test]
fn tab_menu_close_left_removes_tabs_before_target() {
    let mut app = app();
    app.navigation_tabs.preview_tabs = vec![
        preview_tab("/tmp/a.txt", "a"),
        preview_tab("/tmp/b.txt", "b"),
        preview_tab("/tmp/c.txt", "c"),
    ];
    app.navigation_tabs.active_preview_path = Some("/tmp/a.txt".to_string());

    let _ = update(&mut app, PreviewMessage::TabMenuCloseLeft("/tmp/b.txt".to_string()));

    assert_eq!(
        app.navigation_tabs.preview_tabs.iter().map(|tab| tab.path.as_str()).collect::<Vec<_>>(),
        vec!["/tmp/b.txt", "/tmp/c.txt"]
    );
    assert_eq!(app.navigation_tabs.active_preview_path.as_deref(), Some("/tmp/b.txt"));
}

#[test]
fn tab_menu_close_right_removes_tabs_after_target() {
    let mut app = app();
    app.navigation_tabs.preview_tabs = vec![
        preview_tab("/tmp/a.txt", "a"),
        preview_tab("/tmp/b.txt", "b"),
        preview_tab("/tmp/c.txt", "c"),
    ];
    app.navigation_tabs.active_preview_path = Some("/tmp/c.txt".to_string());

    let _ = update(&mut app, PreviewMessage::TabMenuCloseRight("/tmp/b.txt".to_string()));

    assert_eq!(
        app.navigation_tabs.preview_tabs.iter().map(|tab| tab.path.as_str()).collect::<Vec<_>>(),
        vec!["/tmp/a.txt", "/tmp/b.txt"]
    );
    assert_eq!(app.navigation_tabs.active_preview_path.as_deref(), Some("/tmp/b.txt"));
}

#[test]
fn tab_menu_close_missing_target_only_dismisses_menu() {
    let mut app = app();
    app.navigation_tabs.preview_tabs.push(preview_tab("/tmp/a.txt", "a"));
    app.navigation_tabs.active_preview_path = Some("/tmp/a.txt".to_string());
    app.navigation_tabs.preview_tab_menu_path = Some("/tmp/missing.txt".to_string());
    app.navigation_tabs.preview_tab_menu_pos = Some(iced::Point::new(1.0, 2.0));

    let _ = update(&mut app, PreviewMessage::TabMenuCloseLeft("/tmp/missing.txt".to_string()));

    assert_eq!(app.navigation_tabs.preview_tabs.len(), 1);
    assert_eq!(app.navigation_tabs.active_preview_path.as_deref(), Some("/tmp/a.txt"));
    assert!(app.navigation_tabs.preview_tab_menu_path.is_none());
    assert!(app.navigation_tabs.preview_tab_menu_pos.is_none());
}

#[test]
fn tab_menu_close_right_missing_target_only_dismisses_menu() {
    let mut app = app();
    app.navigation_tabs.preview_tabs.push(preview_tab("/tmp/a.txt", "a"));
    app.navigation_tabs.active_preview_path = Some("/tmp/a.txt".to_string());
    app.navigation_tabs.preview_tab_menu_path = Some("/tmp/missing.txt".to_string());
    app.navigation_tabs.preview_tab_menu_pos = Some(iced::Point::new(1.0, 2.0));

    let _ = update(&mut app, PreviewMessage::TabMenuCloseRight("/tmp/missing.txt".to_string()));

    assert_eq!(app.navigation_tabs.preview_tabs.len(), 1);
    assert_eq!(app.navigation_tabs.active_preview_path.as_deref(), Some("/tmp/a.txt"));
    assert!(app.navigation_tabs.preview_tab_menu_path.is_none());
    assert!(app.navigation_tabs.preview_tab_menu_pos.is_none());
}

#[test]
fn tab_menu_close_all_clears_tabs_active_path_and_menu() {
    let mut app = app();
    app.navigation_tabs.preview_tabs = vec![preview_tab("/tmp/a.txt", "a"), preview_tab("/tmp/b.txt", "b")];
    app.navigation_tabs.active_preview_path = Some("/tmp/a.txt".to_string());
    app.navigation_tabs.preview_tab_menu_path = Some("/tmp/a.txt".to_string());
    app.navigation_tabs.preview_tab_menu_pos = Some(iced::Point::new(1.0, 2.0));

    let _ = update(&mut app, PreviewMessage::TabMenuCloseAll);

    assert!(app.navigation_tabs.preview_tabs.is_empty());
    assert!(app.navigation_tabs.active_preview_path.is_none());
    assert!(app.navigation_tabs.preview_tab_menu_path.is_none());
    assert!(app.navigation_tabs.preview_tab_menu_pos.is_none());
}

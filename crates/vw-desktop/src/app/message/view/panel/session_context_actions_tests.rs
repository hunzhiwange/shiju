use super::{
    create_project_directory_on_disk, format_session_markdown, sanitize_export_filename, update,
};
use crate::app::message::ViewMessage;
use crate::app::{App, models};

fn test_app() -> App {
    App::new().0
}

fn sample_session(id: &str, project_id: &str, directory: &str, title: &str) -> session_info::Info {
    session_info::Info {
        id: id.to_owned(),
        slug: id.to_owned(),
        project_id: project_id.to_owned(),
        directory: directory.to_owned(),
        parent_id: None,
        summary: None,
        share: None,
        title: title.to_owned(),
        version: "1".to_owned(),
        time: session_info::TimeInfo { created: 1, updated: 2, compacting: None, archived: None },
        permission: None,
        revert: None,
        fork_execution_started: None,
    }
}

#[test]
fn sanitize_export_filename_replaces_illegal_chars_and_falls_back() {
    assert_eq!(sanitize_export_filename("   "), "chat-transcript");
    assert_eq!(sanitize_export_filename("...///:::***"), "chat-transcript");
    assert_eq!(
        sanitize_export_filename("  升级 0.9.24: 修复 / 合并?  "),
        "升级 0.9.24- 修复 - 合并"
    );
    let long_title = "a".repeat(120);
    assert_eq!(sanitize_export_filename(&long_title).len(), 80);
}

#[test]
fn format_session_markdown_renders_heading_directory_and_non_empty_messages() {
    let messages = vec![
        models::ChatMessage {
            role: models::ChatRole::User,
            content: "帮我检查分区排序".into(),
            model: None,
            think_timing: Vec::new(),
            processing_timing: None,
        },
        models::ChatMessage {
            role: models::ChatRole::Assistant,
            content: "   ".into(),
            model: Some("gpt-5".into()),
            think_timing: Vec::new(),
            processing_timing: None,
        },
        models::ChatMessage {
            role: models::ChatRole::Assistant,
            content: "已支持置顶与自定义分区手动排序。".into(),
            model: Some("gpt-5".into()),
            think_timing: Vec::new(),
            processing_timing: None,
        },
    ];
    let md = format_session_markdown("升级两个项目", "/workspace/shiju", &messages);
    assert!(md.starts_with("# 升级两个项目\n"));
    assert!(md.contains("- 工作目录: `/workspace/shiju`"));
    assert!(md.contains("## User\n\n帮我检查分区排序\n"));
    assert!(md.contains("## Assistant (gpt-5)\n\n已支持置顶与自定义分区手动排序。\n"));
    assert_eq!(md.matches("## Assistant").count(), 1);
}

#[test]
fn toggle_session_unread_updates_runtime_and_closes_menus() {
    let mut app = test_app();
    app.workspace_state.session_menu_id = Some("sess-1".into());

    let _ = update(
        &mut app,
        ViewMessage::ToggleSessionUnread { session_id: "sess-1".into(), unread: true },
    );
    assert_eq!(app.workspace_state.session_menu_id, None);
    assert!(app.get_session_runtime_mut("sess-1").has_unseen_success);

    let _ = update(
        &mut app,
        ViewMessage::ToggleSessionUnread { session_id: "sess-1".into(), unread: false },
    );
    assert!(!app.get_session_runtime_mut("sess-1").has_unseen_success);
}

#[test]
fn session_moved_to_project_finished_migrates_lists_and_pin_projection() {
    let mut app = test_app();
    app.navigation_tabs.project_path = Some("/workspace/dst".into());
    app.workspace_state.recent_projects = vec!["/workspace/src".into(), "/workspace/dst".into()];
    app.workspace_state.project_sessions.insert(
        "/workspace/src".into(),
        vec![sample_session("s-move", "proj-src", "/workspace/src", "迁移会话")],
    );
    app.session_ui_projection.apply_pin(("proj-src".into(), "s-move".into()), true);

    let updated = sample_session("s-move", "proj-dst", "/workspace/dst", "迁移会话");
    let _ = update(
        &mut app,
        ViewMessage::SessionMovedToProjectFinished {
            session_id: "s-move".into(),
            old_project_id: "proj-src".into(),
            target_directory: "/workspace/dst".into(),
            result: Ok(updated),
        },
    );

    assert!(app.workspace_state.project_sessions["/workspace/src"].is_empty());
    assert_eq!(app.workspace_state.project_sessions["/workspace/dst"][0].id, "s-move");
    assert_eq!(app.session_state.sessions[0].id, "s-move");
    assert!(!app.session_ui_projection.pinned.contains(&("proj-src".into(), "s-move".into())));
    assert!(app.session_ui_projection.pinned.contains(&("proj-dst".into(), "s-move".into())));
}

#[test]
fn create_project_modal_state_transitions_and_disk_creation() {
    let mut app = test_app();
    app.navigation_tabs.project_path = Some("/workspace/existing-app".into());

    let _ = update(&mut app, ViewMessage::OpenCreateProjectModal);
    let modal = app.navigation_sidebar.create_project_modal.as_ref().expect("modal opened");
    assert_eq!(modal.parent_directory, "/workspace");
    assert!(modal.init_git);

    let _ = update(&mut app, ViewMessage::CreateProjectNameChanged("demo-proj".into()));
    let _ = update(&mut app, ViewMessage::CreateProjectInitGitToggled(false));
    let modal = app.navigation_sidebar.create_project_modal.as_ref().expect("modal updated");
    assert_eq!(modal.name, "demo-proj");
    assert!(!modal.init_git);

    let _ = update(&mut app, ViewMessage::CreateProjectCancelled);
    assert!(app.navigation_sidebar.create_project_modal.is_none());

    let temp_root =
        std::env::temp_dir().join(format!("shiju-create-project-test-{}", runtime_time::now_ms()));
    std::fs::create_dir_all(&temp_root).expect("temp parent");
    let target = temp_root.join("new-repo");
    let created = create_project_directory_on_disk(target.clone(), false).expect("created dir");
    assert_eq!(std::path::Path::new(&created), target.as_path());
    assert!(target.is_dir());
    let _ = std::fs::remove_dir_all(&temp_root);
}

#[test]
fn regenerated_title_cannot_override_a_rename_or_cross_accounts() {
    use desktop_workspace::views::project::components::session_actions::Action;
    let mut app = test_app();
    app.session_state.sessions.push(sample_session("chat", "proj", "/project", "original"));
    let generation = app.session_state.gateway_user_generation;
    let response = |generation| {
        ViewMessage::SessionAction(Action::Regenerated {
            generation,
            id: "chat".into(),
            previous: "original".into(),
            title: Ok("generated".into()),
        })
    };
    let _ = update(&mut app, response(generation.wrapping_add(1)));
    assert_eq!(app.session_state.sessions[0].title, "original");
    app.session_state.sessions[0].title = "manual".into();
    let _ = update(&mut app, response(generation));
    assert_eq!(app.session_state.sessions[0].title, "manual");
}

#[test]
fn snooze_and_wake_do_not_remove_pins() {
    use desktop_workspace::views::project::components::session_actions::{Action, Placement};
    let mut app = test_app();
    let key = ("proj".to_string(), "chat".to_string());
    app.session_state.sessions.push(sample_session("chat", "proj", "/project", "original"));
    app.session_ui_projection.apply_pin(key.clone(), true);
    let _ = update(&mut app, ViewMessage::SessionAction(Action::Snooze("chat".into(), None)));
    assert_eq!(
        app.navigation_sidebar.custom_sections.follow_up["chat"].placement,
        Placement::Snoozed(None)
    );
    let _ = update(&mut app, ViewMessage::SessionAction(Action::Wake("chat".into())));
    assert!(!app.navigation_sidebar.custom_sections.follow_up.contains_key("chat"));
    assert!(app.session_ui_projection.pinned.contains(&key));
}

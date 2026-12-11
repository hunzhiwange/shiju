// 验证全局搜索浮层、查询缓存与会话结果导航行为。

#![allow(unused_must_use)]
use super::*;
use crate::app::models::{ChatMessage, ChatRole};

fn chat_message(content: &str) -> ChatMessage {
    ChatMessage {
        role: ChatRole::User,
        content: content.to_string(),
        model: None,
        think_timing: Vec::new(),
        processing_timing: None,
    }
}

fn app() -> App {
    App::new().0
}

fn session_info(id: &str, directory: &str) -> session_info::Info {
    session_info::Info {
        id: id.to_string(),
        slug: id.to_string(),
        project_id: "project".to_string(),
        directory: directory.to_string(),
        parent_id: None,
        summary: None,
        share: None,
        title: id.to_string(),
        version: "1".to_string(),
        time: session_info::TimeInfo {
            created: 1,
            updated: 1,
            compacting: None,
            archived: None,
        },
        permission: None,
        fork_execution_started: None,
        revert: None,
    }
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

async fn task_contains_widget_action(task: Task<Message>) -> bool {
    use iced_runtime::futures::futures::StreamExt;

    let Some(mut stream) = iced_runtime::task::into_stream(task) else {
        return false;
    };
    while let Some(action) = stream.next().await {
        if matches!(action, iced_runtime::Action::Widget(_)) {
            return true;
        }
    }
    false
}

#[test]
fn input_changed_refreshes_cache_without_closing_overlay_for_blank_query() {
    let mut app = app();
    app.search.show_search_overlay = true;
    app.navigation_tabs.project_path = Some("/workspace".to_string());
    app.set_file_index("/workspace", vec!["src/query.rs".to_string(), "src/other.rs".to_string()]);

    update(&mut app, SearchMessage::InputChanged("  query  ".to_string()));
    assert_eq!(app.search.search_text, "  query  ");
    assert!(app.search.show_search_overlay);
    assert_eq!(app.workspace_state.search_panel_file_cache_query, "query");
    assert_eq!(app.cached_search_panel_file_results(), ["src/query.rs"]);

    update(&mut app, SearchMessage::InputChanged("   ".to_string()));
    assert_eq!(app.search.search_text, "   ");
    assert!(app.search.show_search_overlay);
    assert!(app.workspace_state.search_panel_file_cache_query.is_empty());
    assert_eq!(app.cached_search_panel_file_results(), ["src/query.rs", "src/other.rs"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn open_clears_previous_query_shows_overlay_and_focuses_input() {
    let mut app = app();
    app.navigation_tabs.project_path = Some("/workspace".to_string());
    app.set_file_index("/workspace", vec!["src/lib.rs".to_string()]);
    app.search.search_text = "missing".to_string();
    app.refresh_search_panel_file_cache();
    assert!(app.cached_search_panel_file_results().is_empty());

    let task = update(&mut app, SearchMessage::Open);

    assert!(app.search.search_text.is_empty());
    assert!(app.search.show_search_overlay);
    assert_eq!(app.cached_search_panel_file_results(), ["src/lib.rs"]);
    assert!(task_contains_widget_action(task).await);
}

#[test]
fn ctrl_p_in_the_editor_opens_the_file_picker() {
    use crate::app::message::{ViewMessage, view};
    use iced::keyboard::{Key, Modifiers};

    let mut app = app();
    app.navigation_tabs.screen = crate::app::Screen::Preview;
    app.navigation_tabs.project_path = Some("/workspace".into());
    view::update(
        &mut app,
        ViewMessage::GlobalKeyPressed(Key::Character("p".into()), Modifiers::CTRL),
    );
    assert!(app.search.show_search_overlay);
    assert_eq!(app.search.file_target, Some(FileTarget::Preview));
}

#[test]
fn editor_file_search_excludes_projects_and_opens_in_the_preview() {
    let mut app = app();
    app.navigation_tabs.screen = crate::app::Screen::Project;
    app.navigation_tabs.project_path = Some("/workspace".into());
    app.set_file_index("/workspace", vec!["/workspace/src/main.rs".into()]);
    app.workspace_state.recent_projects.push("/workspace/main".into());
    update(&mut app, SearchMessage::OpenFiles(FileTarget::Preview));
    update(&mut app, SearchMessage::InputChanged("main".into()));
    assert_eq!(search_panel::data(&app).result_count(), 1);
    update(&mut app, SearchMessage::Navigate { down: true });
    update(&mut app, SearchMessage::SelectCurrent);
    assert_eq!(app.navigation_tabs.active_preview_path.as_deref(), Some("/workspace/src/main.rs"));
    assert!(!app.search.show_search_overlay);
    assert!(app.search.file_target.is_none());
}

#[test]
fn select_file_opens_a_resource_tab_and_hides_overlay() {
    let mut app = app();
    app.search.show_search_overlay = true;

    update(&mut app, SearchMessage::SelectFile("/tmp/data.json".to_string()));

    let id = crate::app::message::view::panel::tabs::active_work_resource_tab(&app)
        .expect("file resource tab");
    assert_eq!(crate::app::resource_tabs::title(&app, id), "data.json");
    assert!(app.project_input.file_url_input.is_empty());
    assert!(!app.search.show_search_overlay);
}

#[test]
fn arrow_navigation_crosses_result_groups_and_enter_uses_the_highlighted_file() {
    let mut app = app();
    app.navigation_tabs.project_path = Some("/workspace".into());
    app.set_file_index("/workspace", vec!["src/needle.rs".into()]);
    app.workspace_state.recent_projects = vec!["/workspace/needle".into()];
    app.session_state.sessions = vec![session_info("needle-session", "/workspace")];

    update(&mut app, SearchMessage::Open);
    update(&mut app, SearchMessage::Navigate { down: true });
    assert_eq!(app.search.selected_result, None);
    update(&mut app, SearchMessage::InputChanged("needle".into()));

    for (down, index) in [(true, 0), (true, 1), (true, 2), (true, 2), (false, 1), (false, 0)] {
        update(&mut app, SearchMessage::Navigate { down });
        assert_eq!(app.search.selected_result, Some(index));
    }

    update(&mut app, SearchMessage::SelectCurrent);
    let id = crate::app::message::view::panel::tabs::active_work_resource_tab(&app)
        .expect("file resource tab");
    assert_eq!(crate::app::resource_tabs::title(&app, id), "needle.rs");
    assert!(!app.search.show_search_overlay);
}

#[tokio::test(flavor = "multi_thread")]
async fn select_session_with_known_directory_routes_to_project_session() {
    let mut app = app();
    app.search.show_search_overlay = true;
    app.session_state.sessions = vec![session_info("session-1", "/workspace")];

    let messages = collect_task_messages(update(
        &mut app,
        SearchMessage::SelectSession("session-1".to_string()),
    ))
    .await;

    assert!(!app.search.show_search_overlay);
    assert!(app.session_state.active_session_id.is_none());
    assert!(matches!(
        messages.as_slice(),
        [Message::Project(
            crate::app::message::project::ProjectMessage::OpenProjectSessionPressed(path, id)
        )] if path == "/workspace" && id == "session-1"
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn child_session_navigation_search_without_directory_defers_to_project_route() {
    let mut app = app();
    app.session_state.active_session_id = Some("previous-session".into());
    app.chat_view.chat = vec![chat_message("parent content")];

    let messages = collect_task_messages(update(
        &mut app,
        SearchMessage::SelectSession("uncached-child".into()),
    ))
    .await;

    assert_eq!(app.session_state.active_session_id.as_deref(), Some("previous-session"));
    assert_eq!(app.chat_view.chat[0].content, "parent content");
    assert!(matches!(
        messages.as_slice(),
        [Message::Project(
            crate::app::message::project::ProjectMessage::OpenProjectSessionPressed(path, id)
        )] if path.is_empty() && id == "uncached-child"
    ));
}

#[test]
fn select_project_hides_overlay_before_returning_open_task() {
    let mut app = app();
    app.search.show_search_overlay = true;

    update(&mut app, SearchMessage::SelectProject("/tmp/project".to_string()));

    assert!(!app.search.show_search_overlay);
}

#[test]
fn test_module_is_wired() {
    let module = std::hint::black_box(module_path!());

    assert!(module.ends_with("projects_tests"));
}

async fn collect_task_messages(task: iced::Task<crate::app::Message>) -> Vec<crate::app::Message> {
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

#[tokio::test]
async fn project_settings_refresh_task_reloads_agents_and_skills_for_project() {
    let messages =
        collect_task_messages(super::project_settings_refresh_task("/repo/alpha".to_string()))
            .await;

    assert!(messages.iter().any(|message| matches!(
        message,
        crate::app::Message::Settings(settings)
            if matches!(
                settings.as_ref(),
                crate::app::message::settings::SettingsMessage::Agents(
                    crate::app::message::settings::AgentsMessage::ProjectChanged(project_path)
                ) if project_path == "/repo/alpha"
            )
    )));
    assert!(messages.iter().any(|message| matches!(
        message,
        crate::app::Message::Settings(__inner)
     if matches!(__inner.as_ref(), crate::app::message::settings::SettingsMessage::SkillsRefresh))));
}

#[tokio::test]
async fn open_first_recent_project_or_home_goes_home_when_no_projects_remain() {
    let (mut app, _) = crate::app::App::new();
    app.workspace_state.recent_projects.clear();

    let messages = collect_task_messages(app.open_first_recent_project_or_home()).await;

    assert!(messages.iter().any(|message| matches!(
        message,
        crate::app::Message::View(__inner)
     if matches!(__inner.as_ref(), crate::app::message::ViewMessage::GoHome))));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn cached_project_keeps_files_visible_and_schedules_both_file_and_git_refreshes() {
    let (mut app, _) = crate::app::App::new();
    app.navigation_tabs.project_path = Some("/repo/b".into());
    app.set_file_index("/repo/b", vec!["/repo/b/README.md".into()]);
    app.git.selected_git_worktree_directory = Some("/repo/a".into());
    app.git.git_changed_files_repo_path = Some("/repo/a".into());
    app.git.git_changed_files.push("old.rs".into());

    let refresh = app.refresh_project_files_and_git();

    assert_eq!(refresh.units(), 2);
    assert_eq!(app.current_file_index(), ["/repo/b/README.md"]);
    assert!(app.git.selected_git_worktree_directory.is_none());
    assert!(app.git.git_changed_files_repo_path.is_none());
    assert!(app.git.git_changed_files.is_empty());
}

#[test]
fn open_project_immediately_moves_agent_settings_to_new_project_scope() {
    let (mut app, _) = crate::app::App::new();
    app.agents_settings.project_path = Some("/repo/old".to_string());
    app.agents_settings.loading = false;

    let _ = app.open_project("/repo/new".to_string());

    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some("/repo/new"));
    assert_eq!(app.agents_settings.project_path.as_deref(), Some("/repo/new"));
    assert!(app.agents_settings.loading);
}

#[test]
fn open_project_does_not_wait_for_chat_preferences() {
    use crate::app::config::desktop_test_gateway::{TestServer, set_gateway_port, temp_home};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::Duration;

    let (_lock, home, _guard) = temp_home();
    let (mut app, _) = crate::app::App::new();
    let (returned, release) = mpsc::channel();
    let release = Mutex::new(release);
    let blocked = Arc::new(AtomicBool::new(false));
    let observed = Arc::clone(&blocked);
    let server = TestServer::start_matching(
        1,
        |request| request.path.starts_with("/v1/desktop/project-preferences?"),
        move |request| {
            assert_eq!(request.method, "GET");
            observed.store(
                release.lock().unwrap().recv_timeout(Duration::from_secs(2)).is_err(),
                Ordering::SeqCst,
            );
            (200, r#"{"model":"project-model"}"#)
        },
    );
    set_gateway_port(server.port);

    app.project_input.project_path_input = home.path().display().to_string();
    let task = app.update(crate::app::Message::Project(Box::new(
        crate::app::message::ProjectMessage::OpenProjectPressed,
    )));
    returned.send(()).unwrap();
    assert!(!blocked.load(Ordering::SeqCst), "opening waited for the project preference GET");

    let received = project_preferences_loaded(task);
    let _ = app.update(received);
    assert_eq!(app.session_state.model, "project-model");
    assert_eq!(server.take_requests().len(), 1);
}

fn project_preferences_loaded(task: iced::Task<crate::app::Message>) -> crate::app::Message {
    tokio::runtime::Runtime::new().unwrap().block_on(wait_for_project_preferences(task))
}

async fn wait_for_project_preferences(
    task: iced::Task<crate::app::Message>,
) -> crate::app::Message {
    use iced_runtime::futures::futures::StreamExt;
    let mut stream = iced_runtime::task::into_stream(task).unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while let Some(action) = stream.next().await {
            if let iced_runtime::Action::Output(
                message @ crate::app::Message::ProjectChatPreferencesLoaded(..),
            ) = action
            {
                return message;
            }
        }
        panic!("project preference task emitted no result");
    })
    .await
    .expect("project preference task should finish")
}

#[test]
fn project_preferences_ignore_an_earlier_visit_and_keep_the_draft() {
    use crate::app::config::desktop_test_gateway::{TestServer, set_gateway_port, temp_home};
    use crate::app::{App, Message, message::ViewMessage};
    use std::sync::atomic::{AtomicUsize, Ordering};

    let (_lock, _home, _guard) = temp_home();
    let (mut app, _) = App::new();
    let visits = AtomicUsize::new(0);
    let server = TestServer::start_matching(
        3,
        |request| request.path.starts_with("/v1/desktop/project-preferences?"),
        move |_| match visits.fetch_add(1, Ordering::SeqCst) {
            0 => (200, r#"{"model":"first-a"}"#),
            1 => (200, r#"{"model":"project-b"}"#),
            _ => (200, r#"{"model":"latest-a"}"#),
        },
    );
    set_gateway_port(server.port);
    let first_a = project_preferences_loaded(app.open_project("/repo/a".into()));
    let project_b = project_preferences_loaded(app.open_project("/repo/b".into()));
    let latest_a = project_preferences_loaded(
        app.update(Message::View(Box::new(ViewMessage::TabSelected("project_/repo/a".into())))),
    );
    app.current_session_runtime_mut().input_editor =
        iced::widget::text_editor::Content::with_text("draft kept");

    let _ = app.update(latest_a);
    let _ = app.update(project_b);
    let _ = app.update(first_a);

    assert_eq!(app.session_state.model, "latest-a");
    assert_eq!(app.current_session_runtime().model, "latest-a");
    assert_eq!(app.current_session_runtime().input_editor.text(), "draft kept");
    assert_eq!(server.take_requests().len(), 3);
}

#[test]
fn late_project_read_preserves_a_manual_model_selection() {
    use crate::app::config::desktop_test_gateway::{TestServer, set_gateway_port, temp_home};
    use crate::app::{App, Message, message::ChatMessage};
    use serde_json::{Value, json};
    use std::sync::{Mutex, mpsc};
    use std::time::Duration;

    let (_lock, _home, _guard) = temp_home();
    let (mut app, _) = App::new();
    app.session_state.model = "global-default".into();
    let (get_started, get_seen) = tokio::sync::oneshot::channel();
    let get_started = Mutex::new(Some(get_started));
    let (release_get, allow_response) = mpsc::channel();
    let allow_response = Mutex::new(allow_response);
    let server = TestServer::start_matching(
        4,
        |request| request.path.starts_with("/v1/desktop/"),
        move |request| match request.method.as_str() {
            "GET" if request.path.ends_with("%2Fa") => {
                (200, r#"{"model":"project-a","acp_agent":"coder"}"#)
            }
            "GET" if request.path.ends_with("%2Fb") => {
                get_started.lock().unwrap().take().unwrap().send(()).unwrap();
                allow_response.lock().unwrap().recv_timeout(Duration::from_secs(5)).unwrap();
                (200, r#"{"model":"project-b"}"#)
            }
            "PUT" | "PATCH" => (200, "{}"),
            _ => panic!("unexpected desktop request {request:?}"),
        },
    );
    set_gateway_port(server.port);
    let first = project_preferences_loaded(app.open_project("/repo/a".into()));
    let _ = app.update(first);
    assert_eq!(app.session_state.model, "project-a");
    assert_eq!(app.session_state.acp_agent.as_deref(), Some("coder"));
    let load = app.open_project("/repo/b".into());
    assert_eq!(app.current_session_runtime().model, "global-default");
    assert_eq!(app.current_session_runtime().acp_agent, None);

    let messages = tokio::runtime::Runtime::new().unwrap().block_on(async {
        let load = wait_for_project_preferences(load);
        tokio::pin!(load);
        tokio::select! {
            result = &mut load => panic!("GET finished before local selection: {result:?}"),
            seen = tokio::time::timeout(Duration::from_secs(5), get_seen) => seen.unwrap().unwrap(),
        }
        let saves = app.update(Message::Chat(Box::new(ChatMessage::ModelSelected("local-model".into()))));
        release_get.send(()).unwrap();
        let _ = app.update(load.await);
        assert_eq!(app.current_session_runtime().model, "local-model");

        tokio::time::timeout(Duration::from_secs(5), collect_task_messages(saves)).await.unwrap()
    });
    assert_eq!(messages.len(), 2);
    for message in messages {
        let _ = app.update(message);
    }
    let requests = server.take_requests();
    let global = requests.iter().find(|request| request.method == "PATCH").unwrap();
    assert_eq!(global.path, "/v1/desktop/preferences");
    let project = requests.iter().find(|request| request.method == "PUT").unwrap();
    assert!(project.path.ends_with("%2Fb"));
    for request in [global, project] {
        let patch: Value = serde_json::from_str(&request.body).unwrap();
        assert_eq!(patch, json!({"model":"local-model","acp_agent":null}));
    }
    assert!(app.desktop_preferences_persistence.wait_for_idle().is_none());
}

#[test]
fn open_project_resets_git_capability_until_project_info_loads() {
    let (mut app, _task) = crate::app::App::new();
    app.navigation_tabs.project_path = Some("/repo/old".to_string());
    app.workspace_state.project_is_git_repo = true;

    let _ = app.open_project("/repo/new".to_string());

    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some("/repo/new"));
    assert!(!app.workspace_state.project_is_git_repo);
}

#[test]
fn reset_task_board_project_state_clears_project_scoped_board_runtime() {
    let (mut app, _task) = crate::app::App::new();
    let mut task = crate::app::task::Task::new(1);
    task.id = "T-old-project".to_string();
    task.status = crate::app::task::TaskStatus::Running;
    app.task_board.task_board_tasks = vec![task.clone()];
    app.task_board.task_board_executor.start_task(&task.id);
    app.task_board.scheduler_dispatch_enabled = Some(true);
    app.task_board.task_board_selected_tasks.insert(task.id.clone());
    app.task_board.task_board_viewing_logs = Some(task);
    app.task_board.task_board_worktree_snapshot_loading = true;
    app.workspace_state.project_is_git_repo = true;

    app.reset_task_board_project_state();

    assert!(!app.workspace_state.project_is_git_repo);
    assert!(app.task_board.task_board_tasks.is_empty());
    assert!(app.task_board.task_board_executor.running_tasks.is_empty());
    assert_eq!(app.task_board.scheduler_dispatch_enabled, Some(true));
    assert!(app.task_board.task_board_selected_tasks.is_empty());
    assert!(app.task_board.task_board_viewing_logs.is_none());
    assert!(!app.task_board.task_board_worktree_snapshot_loading);
}

#[test]
fn switch_project_terminal_keeps_hidden_project_without_pty() {
    let (mut app, _task) = crate::app::App::new();
    assert!(app.terminal.tabs.is_empty());
    app.terminal.is_visible = false;

    assert!(app.switch_project_terminal(None, Some("/repo/lazy".to_string())));

    assert!(!app.terminal.is_visible);
    assert!(app.terminal.tabs.is_empty());
    assert_eq!(app.terminal.active_id, None);
}

#[test]
fn switch_project_terminal_is_noop_for_matching_paths() {
    let (mut app, _task) = crate::app::App::new();

    let created = app
        .switch_project_terminal(Some("/repo/alpha".to_string()), Some("/repo/alpha".to_string()));

    assert!(!created);
    assert!(app.terminals_by_project.is_empty());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn switching_to_a_page_without_a_project_keeps_the_current_terminal() {
    let (_lock, _home, _environment) = crate::app::config::desktop_test_gateway::temp_home();
    let (mut app, _) = crate::app::App::new();
    let project = "/repo/alpha".to_string();
    app.terminal.height = 240.0;

    for visible in [false, true] {
        app.navigation_tabs.project_path = None;
        app.terminal.set_visible(visible);
        assert!(!app.switch_project_terminal(Some(project.clone()), None));
        assert_eq!(app.terminal_project_path(), Some(project.as_str()));
        assert!(app.terminals_by_project.is_empty());
        assert_eq!(app.terminal.is_visible, visible);
        assert_eq!(app.terminal.height, 240.0);

        app.navigation_tabs.project_path = Some(project.clone());
        assert!(!app.switch_project_terminal(None, Some(project.clone())));
        assert!(app.terminal_project_override.is_none());
    }
}

#[test]
fn switch_project_terminal_creates_new_terminal_then_restores_cached_state() {
    let (mut app, _task) = crate::app::App::new();
    app.terminal.is_visible = true;

    assert!(app.switch_project_terminal(None, Some("/repo/alpha".to_string())));
    assert!(!app.terminal.is_visible);
    app.terminal.is_visible = false;
    assert!(
        app.switch_project_terminal(
            Some("/repo/alpha".to_string()),
            Some("/repo/beta".to_string()),
        )
    );

    assert!(!app.terminal.is_visible);
    app.terminal.is_visible = true;
    let restored = app
        .switch_project_terminal(Some("/repo/beta".to_string()), Some("/repo/alpha".to_string()));

    assert!(!restored);
    assert!(!app.terminal.is_visible);
    assert!(app.terminals_by_project.contains_key("/repo/beta"));
}

#[test]
fn open_project_creates_a_tab_and_waits_for_the_gateway_project_list() {
    let (mut app, _task) = crate::app::App::new();
    app.navigation_tabs.open_tabs.clear();
    app.navigation_tabs.project_path = None;
    app.navigation_tabs.active_tab_id = None;
    app.workspace_state.recent_projects.clear();
    app.workspace_state.recent_projects_edits.clear();
    let mut meta = recent_meta("/repo/alpha");
    meta.name = "Alpha Project".to_string();
    app.workspace_state.recent_projects_meta = vec![meta];

    let _ = app.open_project("/repo/alpha".to_string());

    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some("/repo/alpha"));
    assert_eq!(app.navigation_tabs.screen, crate::app::Screen::Project);
    assert_eq!(app.navigation_tabs.active_tab_id.as_deref(), Some("project_/repo/alpha"));
    assert!(app.navigation_tabs.open_tabs.iter().any(|tab| {
        tab.id == "project_/repo/alpha"
            && tab.title == "alpha"
            && tab.screen == crate::app::Screen::Project
            && tab.project_path.as_deref() == Some("/repo/alpha")
    }));
    assert!(app.workspace_state.recent_projects.is_empty());
    assert!(app.workspace_state.recent_projects_edits.is_empty());
    assert!(app.git.selected_branch.is_none());
    assert!(app.git.branches.is_empty());
}


fn recent_meta(path: &str) -> desktop_workspace::project_message::edit_meta::RecentProjectMeta {
    desktop_workspace::project_message::edit_meta::RecentProjectMeta {
        path: path.to_string(),
        name: "Project".to_string(),
        task_board_settings: None,
        session_auto_refresh: desktop_workspace::project_message::edit_meta::default_recent_project_session_auto_refresh(),
        session_refresh_interval_seconds:
            desktop_workspace::project_message::edit_meta::default_recent_project_session_refresh_interval_seconds(),
        icon: None,
        icon_color: None,
        worktree_start_command: None,
    }
}


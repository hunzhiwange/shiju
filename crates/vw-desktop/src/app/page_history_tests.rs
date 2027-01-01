use super::*;
use crate::app::{message::TaskBoardMessage, task::Task as BoardTask};
use desktop_task_board::work_views::{TaskBoardViewMode, WorkProjectTab};

fn ready_app() -> App {
    #[allow(unused_mut)]
    let mut app = App::new().0;
    #[cfg(not(target_arch = "wasm32"))]
    {
        app.startup_state = crate::app::state::NativeStartupState::Ready;
    }
    app
}

fn update(app: &mut App, message: ViewMessage) {
    let _ = app.update(Message::View(Box::new(message)));
}

#[test]
fn stepping_back_and_forward_restores_pages_and_preserves_the_branch_until_navigation() {
    let mut app = ready_app();
    let back = ViewMessage::NavigateHistory(HistoryDirection::Back, None);
    let forward = ViewMessage::NavigateHistory(HistoryDirection::Forward, None);

    update(&mut app, ViewMessage::OpenProjects);
    update(&mut app, ViewMessage::OpenKnowledge);
    assert_eq!(app.navigation_tabs.screen, Screen::Knowledge);

    update(&mut app, back.clone());
    assert_eq!(app.navigation_tabs.screen, Screen::Projects);
    update(&mut app, forward.clone());
    assert_eq!(app.navigation_tabs.screen, Screen::Knowledge);
    update(&mut app, back);
    update(&mut app, ViewMessage::GoHome);
    update(&mut app, forward);
    assert_eq!(app.navigation_tabs.screen, Screen::Home);
}

#[test]
fn settings_entry_is_recorded_once_and_its_tab_can_be_revisited() {
    let mut app = ready_app();
    let back = ViewMessage::NavigateHistory(HistoryDirection::Back, None);
    let forward = ViewMessage::NavigateHistory(HistoryDirection::Forward, None);

    update(&mut app, ViewMessage::OpenSystemSettingsTab(SystemTab::Browser));
    assert!(app.navigation_panels.show_system_settings);
    assert_eq!(app.navigation_panels.system_settings_tab, SystemTab::Browser);

    update(&mut app, back);
    assert!(!app.navigation_panels.show_system_settings);
    assert_eq!(app.navigation_tabs.screen, Screen::Home);

    update(&mut app, forward);
    assert!(app.navigation_panels.show_system_settings);
    assert_eq!(app.navigation_panels.system_settings_tab, SystemTab::Browser);
}

#[test]
fn history_revisits_the_knowledge_catalog_dataset_and_selected_tab() {
    use crate::app::message::KnowledgeToolMessage as Event;
    use desktop_expert_hub::state::KnowledgeDetailTab;

    let mut app = ready_app();
    let back = ViewMessage::NavigateHistory(HistoryDirection::Back, None);
    let forward = ViewMessage::NavigateHistory(HistoryDirection::Forward, None);
    update(&mut app, ViewMessage::OpenKnowledge);
    app.knowledge.datasets.push(
        serde_json::from_value(serde_json::json!({
            "id": "dataset", "name": "Dataset", "description": "",
            "document_count": 0, "chunk_count": 0, "created_at_ms": 0, "updated_at_ms": 0
        }))
        .unwrap(),
    );
    let _ = app.update(Message::Knowledge(Box::new(Event::SelectDataset("dataset".into()))));
    let _ = app.update(Message::Knowledge(Box::new(Event::SelectTab(KnowledgeDetailTab::Retrieval))));
    let _ = app.update(Message::Knowledge(Box::new(Event::ShowDatasetList)));

    update(&mut app, back.clone());
    assert!(!app.knowledge.showing_dataset_list);
    assert_eq!(app.knowledge.selected_dataset_id.as_deref(), Some("dataset"));
    assert_eq!(app.knowledge.active_tab, KnowledgeDetailTab::Retrieval);
    update(&mut app, back);
    assert_eq!(app.knowledge.active_tab, KnowledgeDetailTab::Documents);
    update(&mut app, forward.clone());
    assert_eq!(app.knowledge.active_tab, KnowledgeDetailTab::Retrieval);
    update(&mut app, forward);
    assert!(app.knowledge.showing_dataset_list);
}

#[test]
fn history_reopens_model_details_inside_settings() {
    use crate::app::message::SettingsMessage;
    use desktop_settings_providers::state::{ModelConfigTab, ModelSummary, ProviderModelsSummary};

    let mut app = ready_app();
    let back = ViewMessage::NavigateHistory(HistoryDirection::Back, None);
    let forward = ViewMessage::NavigateHistory(HistoryDirection::Forward, None);
    update(
        &mut app,
        ViewMessage::OpenSystemSettingsTarget(SettingsTarget::Models(ModelConfigTab::Models)),
    );
    app.model_settings.providers.push(ProviderModelsSummary {
        id: "provider".into(),
        name: "Provider".into(),
        models: vec![ModelSummary {
            id: "model".into(),
            name: "Model".into(),
            enabled: true,
            toolcall: false,
            attachment: false,
            context_limit: 0,
            detail: serde_json::Value::Null,
        }],
    });
    let _ = app.update(Message::Settings(Box::new(SettingsMessage::ModelDetailOpen(
        "provider".into(),
        "model".into(),
    ))));
    let _ = app.update(Message::Settings(Box::new(SettingsMessage::ModelDetailClose)));

    update(&mut app, back.clone());
    assert_eq!(app.model_settings.detail_modal.as_ref().unwrap().model_id, "model");
    update(&mut app, back);
    assert!(app.model_settings.detail_modal.is_none());
    update(&mut app, forward);
    assert_eq!(app.model_settings.detail_modal.as_ref().unwrap().model_id, "model");
    assert!(app.navigation_panels.show_system_settings);
}

#[test]
fn history_shortcut_is_scoped_to_the_main_window_and_blocked_by_about_dialog() {
    let mut app = ready_app();
    let main = window::Id::unique();
    app.main_window_id = Some(main);
    update(&mut app, ViewMessage::OpenProjects);

    update(
        &mut app,
        ViewMessage::NavigateHistory(HistoryDirection::Back, Some(window::Id::unique())),
    );
    assert_eq!(app.navigation_tabs.screen, Screen::Projects);

    app.navigation_panels.show_about_modal = true;
    let back = ViewMessage::NavigateHistory(HistoryDirection::Back, Some(main));
    update(&mut app, back.clone());
    assert_eq!(app.navigation_tabs.screen, Screen::Projects);

    app.navigation_panels.show_about_modal = false;
    update(&mut app, back);
    assert_eq!(app.navigation_tabs.screen, Screen::Home);
}

fn board_update(app: &mut App, message: TaskBoardMessage) {
    let _ = app.update(Message::TaskBoard(Box::new(message)));
}

fn viewing_task(app: &App) -> Option<&str> {
    app.task_board.task_board_viewing_logs.as_ref().map(|task| task.id.as_str())
}

#[test]
fn task_board_history_revisits_details_and_explicit_returns_to_the_project_list() {
    let mut app = ready_app();
    let workspace = tempfile::tempdir().unwrap();
    let project_path = workspace.path().to_string_lossy().into_owned();
    let task = BoardTask::new(20);
    let task_id = task.id.clone();
    let back = ViewMessage::NavigateHistory(HistoryDirection::Back, None);
    let forward = ViewMessage::NavigateHistory(HistoryDirection::Forward, None);

    board_update(&mut app, TaskBoardMessage::OpenWorkProject(project_path.clone()));
    board_update(&mut app, TaskBoardMessage::SelectWorkProjectTab(WorkProjectTab::Tasks));
    board_update(&mut app, TaskBoardMessage::SelectWorkDisplayMode(TaskBoardViewMode::List));
    board_update(
        &mut app,
        TaskBoardMessage::TasksLoaded { project_path: project_path.clone(), tasks: vec![task] },
    );
    board_update(
        &mut app,
        TaskBoardMessage::OpenTaskDetail { project_path, task_id: task_id.clone() },
    );
    board_update(&mut app, TaskBoardMessage::BackToProjectTasks);
    assert_eq!(viewing_task(&app), None);

    update(&mut app, back.clone());
    assert_eq!(viewing_task(&app), Some(task_id.as_str()));
    update(&mut app, back);
    assert_eq!(viewing_task(&app), None);
    assert_eq!(app.task_board.work_display_mode(), TaskBoardViewMode::List);
    assert_eq!(app.task_board.work_project.as_ref().unwrap().tab, WorkProjectTab::Tasks);

    update(&mut app, forward.clone());
    assert_eq!(viewing_task(&app), Some(task_id.as_str()));
    update(&mut app, forward);
    assert_eq!(viewing_task(&app), None);
}

#[test]
fn inline_selection_is_navigable_without_recording_automatic_selection() {
    let mut app = ready_app();
    let workspace = tempfile::tempdir().unwrap();
    let project_path = workspace.path().to_string_lossy().into_owned();
    let tasks = vec![BoardTask::new(20), BoardTask::new(20)];
    let back = ViewMessage::NavigateHistory(HistoryDirection::Back, None);
    let forward = ViewMessage::NavigateHistory(HistoryDirection::Forward, None);

    board_update(&mut app, TaskBoardMessage::OpenWorkProjectTasks(project_path.clone()));
    let list_index = app.page_history.index;
    board_update(
        &mut app,
        TaskBoardMessage::TasksLoaded { project_path: project_path.clone(), tasks: tasks.clone() },
    );
    let initial_task = viewing_task(&app).unwrap().to_owned();
    assert_eq!(app.page_history.index, list_index);

    let task_id = tasks.into_iter().find(|task| task.id != initial_task).unwrap().id;
    board_update(
        &mut app,
        TaskBoardMessage::SelectWorkDetailedTask { project_path, task_id: task_id.clone() },
    );
    assert_eq!(viewing_task(&app), Some(task_id.as_str()));
    assert!(app.task_board.work_detail_inline);
    update(&mut app, back);
    assert_eq!(viewing_task(&app), Some(initial_task.as_str()));
    update(&mut app, forward);
    assert_eq!(viewing_task(&app), Some(task_id.as_str()));
    assert!(app.task_board.work_detail_inline);
}

#[test]
fn restoring_a_task_after_leaving_the_board_waits_for_loading_and_keeps_forward_history() {
    let workspace = tempfile::tempdir().unwrap();
    let project_path = workspace.path().to_string_lossy().into_owned();
    let task = BoardTask::new(20);
    let back = ViewMessage::NavigateHistory(HistoryDirection::Back, None);
    let forward = ViewMessage::NavigateHistory(HistoryDirection::Forward, None);

    for task_exists in [true, false] {
        let mut app = ready_app();
        board_update(&mut app, TaskBoardMessage::OpenWorkProjectTasks(project_path.clone()));
        board_update(&mut app, TaskBoardMessage::SelectWorkDisplayMode(TaskBoardViewMode::List));
        board_update(
            &mut app,
            TaskBoardMessage::TasksLoaded {
                project_path: project_path.clone(),
                tasks: vec![task.clone()],
            },
        );
        board_update(
            &mut app,
            TaskBoardMessage::OpenTaskDetail {
                project_path: project_path.clone(),
                task_id: task.id.clone(),
            },
        );
        update(&mut app, ViewMessage::GoHome);

        update(&mut app, back.clone());
        assert_eq!(app.navigation_tabs.screen, Screen::TaskBoard);
        assert!(app.task_board.task_board_loading);
        assert_eq!(viewing_task(&app), None);
        let tasks = if task_exists { vec![task.clone()] } else { vec![] };
        board_update(
            &mut app,
            TaskBoardMessage::TasksLoaded { project_path: project_path.clone(), tasks },
        );
        assert_eq!(viewing_task(&app), task_exists.then_some(task.id.as_str()));
        update(&mut app, forward.clone());
        assert_eq!(app.navigation_tabs.screen, Screen::Home);
    }
}

#[test]
fn page_history_navigation_targets_active_main_window_only() {
    use crate::app::state::window_state::MainWindowState;

    let mut app = ready_app();
    let win_a = window::Id::unique();
    let win_b = window::Id::unique();
    app.register_primary_window(win_a);
    app.insert_secondary_window(win_b, MainWindowState::new_default());

    update(&mut app, ViewMessage::OpenProjects);
    update(&mut app, ViewMessage::OpenKnowledge);
    assert_eq!(app.navigation_tabs.screen, Screen::Knowledge);

    assert!(can_navigate(&app, HistoryDirection::Back, Some(win_a)));
    assert!(!can_navigate(&app, HistoryDirection::Back, Some(win_b)));

    app.main_window_id = Some(win_b);
    assert!(can_navigate(&app, HistoryDirection::Back, Some(win_a)));
    assert!(!can_navigate(&app, HistoryDirection::Back, Some(win_b)));
    app.main_window_id = Some(win_a);

    update(&mut app, ViewMessage::NavigateHistory(HistoryDirection::Back, Some(win_b)));
    assert_eq!(app.navigation_tabs.screen, Screen::Knowledge);

    update(&mut app, ViewMessage::WindowFocused(win_b));
    assert_eq!(app.main_windows.active_id(), Some(win_b));
    update(&mut app, ViewMessage::OpenProjects);
    assert_eq!(app.navigation_tabs.screen, Screen::Projects);

    update(&mut app, ViewMessage::NavigateHistory(HistoryDirection::Back, Some(win_a)));
    assert_eq!(app.navigation_tabs.screen, Screen::Projects);

    update(&mut app, ViewMessage::NavigateHistory(HistoryDirection::Back, Some(win_b)));
    assert_eq!(app.navigation_tabs.screen, Screen::Home);

    update(&mut app, ViewMessage::WindowFocused(win_a));
    assert_eq!(app.navigation_tabs.screen, Screen::Knowledge);
}

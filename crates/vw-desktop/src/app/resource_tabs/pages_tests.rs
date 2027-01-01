use super::*;
use crate::app::resource_tabs::{
    self as tabs, active, active_promoted, apps, tests::project, update,
};
use gateway_desktop_settings::{OpenTab, ProjectResourceTab};

fn open(app: &mut App, event: Event, page: Key) -> u64 {
    let _ = update(app, event);
    let id = tabs::active_launcher(app).unwrap();
    let _ = update(app, Event::OpenPage(id, page));
    assert_eq!(active(app), Some(id));
    assert_page(app, id, page);
    id
}

fn assert_page(app: &App, id: u64, key: Key) {
    let Kind::App(Page::Standalone(entry)) = &tabs::find(app, id).unwrap().kind else {
        panic!("expected an independent page")
    };
    assert_eq!(entry.key, key);
}

#[test]
fn catalog_has_unique_targets_and_round_trips_without_a_project() {
    for (i, entry) in PAGES.iter().enumerate() {
        assert!(PAGES[..i].iter().all(|other| {
            entry.key != other.key && entry.section != other.section && entry.title != other.title
        }));
        let target = OpenTab::Resource {
            resource: ProjectResourceTab::Page { page: entry.key },
            project_path: None,
        };
        let saved = serde_json::to_value(target).unwrap();
        assert!(matches!(
            OpenTab::from_preference(&saved),
            Some(OpenTab::Resource {
                resource: ProjectResourceTab::Page { page },
                project_path: None
            }) if page == entry.key
        ));
        assert_eq!(lookup(entry.key).is_some(), entry.visible());
    }
    assert!(
        OpenTab::from_preference(&serde_json::json!({
            "resource": {"kind": "page", "page": "unknown"}
        }))
        .is_none()
    );
}

#[test]
fn management_tabs_switch_in_place_and_ignore_background_navigation() {
    let mut app = project();
    let _ = app.navigation_tabs.begin_project("/workspace/one");
    let project_tab = app.navigation_tabs.active_tab_id.clone();
    let first = open(&mut app, Event::New, Key::Agents);
    let second = open(&mut app, Event::New, Key::Channels);
    let _ = update(&mut app, Event::SwitchPage(first, Key::Plugins));
    assert_page(&app, first, Key::Agents);
    for page in Agent::ALL {
        let target = navigation(
            second,
            Section::Agent(Agent::Channels),
            Message::View(Box::new(ViewMessage::OpenAgentManagement(Some(page)))),
        );
        let Message::View(view) = target else {
            panic!("the inner tab should stay inside its resource")
        };
        let ViewMessage::ResourceTab(event) = *view else {
            panic!("the inner tab should stay inside its resource")
        };
        let _ = update(&mut app, event);
        assert_eq!(components::system_settings_agents::visible_page(&app), Some(page));
        assert_eq!(app.navigation_tabs.active_tab_id, project_tab);
        assert_eq!(active(&app), Some(second));
        assert_page(&app, first, Key::Agents);
    }
}

#[test]
fn catalog_main_tabs_keep_separate_sections_and_restore_the_selected_page() {
    let mut app = App::new().0;
    let first = open(&mut app, Event::NewMain, Key::Experts);
    let second = open(&mut app, Event::NewMain, Key::Skills);
    let count = app.navigation_tabs.open_tabs.len();
    let target = navigation(
        second,
        Section::Skills(Public::Recommended),
        Message::SkillHub(Box::new(SkillHubMessage::SelectSection(Hub::Experts))),
    );
    let _ = app.update(target);
    assert_eq!(active_promoted(&app), Some(second));
    assert_eq!(app.expert_hub.section, Hub::Experts);
    assert_eq!(app.navigation_tabs.open_tabs.len(), count);
    let _ = update(&mut app, Event::SwitchPage(second, Key::Skills));
    assert_page(&app, first, Key::Experts);
    assert_page(&app, second, Key::Skills);
    assert_eq!(app.expert_hub.public_market.tab, Public::Recommended);
    let mut restored = App::new().0;
    for id in [first, second] {
        let saved = tabs::promoted_target(&app, id).unwrap();
        tabs::restore_promoted(&mut restored, None, saved);
    }
    let mut pages = restored.resource_tabs.tabs.iter();
    assert_page(&restored, pages.next().unwrap().id, Key::Experts);
    assert_page(&restored, pages.next().unwrap().id, Key::Skills);
}

#[test]
fn split_history_keeps_refreshing_only_while_its_tab_is_visible() {
    use crate::app::message::settings::cron_history;
    use crate::app::message::view::panel::tabs::work_resource_tab_id;
    use iced::widget::pane_grid::Direction;

    let mut app = project();
    let history = open(&mut app, Event::NewMain, Key::CronHistory);
    let owner = work_resource_tab_id(history);
    let jobs = open(&mut app, Event::SplitMain(owner.clone(), Direction::Right), Key::Cron);
    assert_eq!(active_promoted(&app), Some(jobs));
    assert_eq!(app.cron_settings.active_tab, Cron::Jobs);
    assert!(cron_history::visible(&app));
    let _ = update(&mut app, Event::NewSubtab(owner));
    assert!(!cron_history::visible(&app));
}

#[test]
fn cron_navigation_tracks_history_for_only_the_active_panel() {
    let mut app = project();
    let first = open(&mut app, Event::New, Key::Cron);
    let second = open(&mut app, Event::New, Key::Cron);
    assert!(components::system_settings_cron::visible(&app));
    app.cron_settings.active_tab = Cron::History;
    let _ = apps::activate(&mut app);
    assert_page(&app, first, Key::Cron);
    assert_page(&app, second, Key::CronHistory);
    let _ = update(&mut app, Event::Select(first));
    let _ = apps::activate(&mut app);
    assert_eq!(app.cron_settings.active_tab, Cron::Jobs);
    assert_page(&app, second, Key::CronHistory);
}

#[test]
fn main_board_launcher_also_owns_its_board() {
    let mut app = project();
    let _ = app.navigation_tabs.begin_project("/workspace/one");
    let _ = update(&mut app, Event::NewMain);
    let id = tabs::active_launcher(&app).unwrap();
    let _ = update(&mut app, Event::OpenBoard(id));
    assert_eq!(app.navigation_tabs.screen, Screen::Project);
    assert_eq!(app.board_project().as_deref(), Some("/workspace/one"));
    assert_eq!(tabs::board::active_id(&app), Some(id));
    assert_eq!(active_promoted(&app), Some(id));
    assert_eq!(app.navigation_tabs.open_project_paths().count(), 1);
}

#[test]
fn panel_board_stays_in_its_launcher_even_with_an_existing_main_board() {
    use crate::app::message::{TaskBoardMessage, task_board};
    use crate::app::state::WorkspaceMode;

    for mode in [WorkspaceMode::Work, WorkspaceMode::Code] {
        let mut app = project();
        app.navigation_mode.workspace_mode = mode;
        let _ = app.navigation_tabs.begin_project("/workspace/one");
        let owner = app.navigation_tabs.active_tab_id.clone().unwrap();
        let _ = update(&mut app, Event::NewMain);
        let main = tabs::active_launcher(&app).unwrap();
        let _ = update(&mut app, Event::OpenBoard(main));
        let _ = app.update(Message::View(Box::new(ViewMessage::TabSelected(owner.clone()))));
        let before: Vec<_> = app.navigation_tabs.open_tabs.iter().map(|t| t.id.clone()).collect();
        let _ = update(&mut app, Event::New);
        let id = tabs::active_launcher(&app).unwrap();
        let _ = update(&mut app, Event::OpenBoard(id));
        assert_eq!(tabs::board::active_id(&app), Some(id));
        assert_eq!(app.navigation_tabs.screen, Screen::Project);
        assert_eq!(app.navigation_tabs.active_tab_id.as_ref(), Some(&owner));
        assert!(app.navigation_tabs.open_tabs.iter().map(|t| &t.id).eq(&before));
        assert!(app.task_board_active());
        assert!(app.task_board.task_board_loading);
        assert!(app.task_board.show_task_board);
        assert!(crate::app::project_order::ProjectList::Page(Screen::TaskBoard).is_visible(&app));
        let _ =
            task_board::update(&mut app, TaskBoardMessage::SearchWorkTasks(Some(String::new())));
        assert!(task_board::history_navigation_blocked(&app));
        let _ = task_board::update(&mut app, TaskBoardMessage::SearchWorkTasks(None));
        let _ = task_board::update(&mut app, TaskBoardMessage::CloseBoard);
        assert!(tabs::find(&app, id).is_none());
        assert!(!app.task_board_active());
        assert!(app.navigation_tabs.open_tabs.iter().map(|t| &t.id).eq(&before));
    }
}

#[test]
fn workspace_board_switches_and_restores_without_creating_a_main_board() {
    use crate::app::message::{TaskBoardMessage, task_board};

    let mut app = project();
    let _ = app.navigation_tabs.begin_project("/workspace/one");
    let _ = task_board::update(&mut app, TaskBoardMessage::ToggleBoard);
    let id = tabs::board::active_id(&app).unwrap();
    let history = task_board::HistoryPage::current(&app).unwrap();
    let _ = app.update(tabs::message(Event::New));
    assert!(!app.task_board_active());
    assert!(history.can_restore(&app));
    let _ = history.restore(&mut app);
    assert_eq!(tabs::board::active_id(&app), Some(id));
    let _ = task_board::update(&mut app, TaskBoardMessage::ToggleBoard);
    assert_eq!(tabs::board::active_id(&app), Some(id));
    assert!(!app.navigation_tabs.open_tabs.iter().any(|t| t.id == task_board::TAB_ID));
    let _ = update(&mut app, Event::Close(id));
    assert!(!history.can_restore(&app));
}

#[test]
fn boards_keep_their_own_filters_drafts_and_workspace_project() {
    use crate::app::message::{TaskBoardMessage, task_board};

    let mut app = project();
    let _ = app.navigation_tabs.begin_project("/workspace/one");
    let owner = app.navigation_tabs.active_tab_id.clone();
    let workspace = app.navigation_tabs.project_path.clone();
    app.task_board.work_filter_query = "main".into();
    app.task_board.task_board_draft.prompt = "workspace draft".into();
    let _ = update(&mut app, Event::New);
    let first = tabs::active_launcher(&app).unwrap();
    let _ = update(&mut app, Event::OpenBoard(first));
    assert!(app.task_board.work_filter_query.is_empty());
    let other = std::env::current_dir().unwrap().to_string_lossy().into_owned();
    let _ = task_board::update(&mut app, TaskBoardMessage::OpenWorkProjectTasks(other.clone()));
    assert_eq!(app.navigation_tabs.active_tab_id, owner);
    assert_eq!(app.navigation_tabs.project_path, workspace);
    assert_eq!(app.board_project().as_ref(), Some(&other));
    app.task_board.work_filter_query = "first".into();
    app.task_board.task_board_draft.prompt = "first draft".into();

    let _ = app.update(tabs::message(Event::New));
    let second = tabs::active_launcher(&app).unwrap();
    let _ = update(&mut app, Event::OpenBoard(second));
    assert_eq!(app.board_project(), &workspace);
    assert!(app.task_board.work_filter_query.is_empty());
    app.task_board.work_filter_query = "second".into();
    let _ = app.update(tabs::message(Event::Select(first)));
    assert_eq!(app.board_project().as_ref(), Some(&other));
    assert_eq!(app.task_board.work_filter_query, "first");
    assert_eq!(app.task_board.task_board_draft.prompt, "first draft");
    let _ = app.update(tabs::message(Event::Close(first)));
    assert_eq!(tabs::board::active_id(&app), Some(second));
    assert_eq!(app.task_board.work_filter_query, "second");
    let _ = app.update(tabs::message(Event::Close(second)));
    assert_eq!(app.navigation_tabs.project_path, workspace);
    assert_eq!(app.navigation_tabs.active_tab_id, owner);
    assert_eq!(app.task_board.work_filter_query, "main");
    assert_eq!(app.task_board.task_board_draft.prompt, "workspace draft");
}

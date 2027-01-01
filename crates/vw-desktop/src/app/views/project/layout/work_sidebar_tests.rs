use iced::advanced::renderer::Headless;
use iced::advanced::{Layout, Shell, clipboard, layout, mouse, renderer, widget::Tree};
use iced::{Event, Font, Pixels, Point, Rectangle, Size, Theme, Vector};
use session_info::{Info, TimeInfo};

use crate::app::message::{ProjectMessage, ShijuAppsMessage, SkillHubMessage, ViewMessage};
use crate::app::state::{
    TaskStatusGroup, WorkSidebarFilterStatus, WorkSidebarTab,
};
use crate::app::{App, Message};

use super::work_sidebar;
use work_sidebar::domain::events as sidebar_events;

const VIEWPORT: Size = Size::new(320.0, 800.0);

#[test]
fn set_thread_pinned_round_trip_and_project_order() {
    let temp = tempfile::tempdir().unwrap();
    let project = "project";
    session_artifact_store::set_thread_pinned(temp.path(), project, "older", true).unwrap();
    let pinned = session_artifact_store::load_pinned_threads(temp.path(), project).unwrap();
    assert!(pinned.contains("older"));
    let older = session("older", "Older", "/workspace/project", 10);
    let newer = session("newer", "Newer", "/workspace/project", 20);
    let pinned_keys = pinned.iter().map(|id| (project.to_string(), id.clone())).collect();
    assert!(
        work_sidebar::compare_sessions(
            &("/workspace/project", &older),
            &("/workspace/project", &newer),
            &pinned_keys
        )
        .is_lt()
    );
    let mut other_project = older.clone();
    other_project.project_id = "other".into();
    assert!(
        work_sidebar::compare_sessions(
            &("/workspace/project", &other_project),
            &("/workspace/project", &newer),
            &pinned_keys
        )
        .is_gt()
    );
    session_artifact_store::set_thread_pinned(temp.path(), project, "older", false).unwrap();
    let unpinned = session_artifact_store::load_pinned_threads(temp.path(), project).unwrap();
    assert!(!unpinned.contains("older"));
    assert!(
        work_sidebar::compare_sessions(
            &("/workspace/project", &older),
            &("/workspace/project", &newer),
            &Default::default()
        )
        .is_gt()
    );
}

fn session(id: &str, title: &str, directory: &str, updated: u64) -> Info {
    Info {
        id: id.to_string(),
        slug: format!("{id}-slug"),
        project_id: "project".to_string(),
        directory: directory.to_string(),
        parent_id: None,
        summary: None,
        share: None,
        title: title.to_string(),
        version: "1".to_string(),
        time: TimeInfo { created: 1, updated, compacting: None, archived: None },
        permission: None,
        fork_execution_started: None,
        revert: None,
    }
}

fn child_session(id: &str, parent_id: &str, title: &str, directory: &str, updated: u64) -> Info {
    let mut session = session(id, title, directory, updated);
    session.parent_id = Some(parent_id.to_string());
    session
}

#[test]
fn work_sidebar_shows_running_draft_until_history_is_available() {
    let mut app = App::new().0;
    let path = "/workspace/project";
    let directory = "/workspace/worktree";
    let id = "first-response";
    app.workspace_state.recent_projects = vec![path.into()];
    app.navigation_tabs.project_path = Some(path.into());
    app.navigation_workspace.work_expanded_spaces.insert(path.into());
    let runtime = app.get_session_runtime_mut(id);
    runtime.draft = Some(crate::app::state::SessionDraft {
        collaboration: Default::default(),
        project_path: path.into(),
        directory: directory.into(),
        history_len: 0,
    });
    assert!(work_sidebar::model(&app).tasks.is_empty());

    let runtime = app.get_session_runtime_mut(id);
    runtime.request_lifecycle.is_requesting = true;
    runtime.request_lifecycle.request_started_ms = 10;
    let running = work_sidebar::model(&app);
    assert_eq!(running.task_total, 1);
    assert_eq!(running.tasks[0].id, id);
    assert!(running.tasks[0].details.pending);
    assert_eq!(running.tasks[0].status, super::super::components::SessionRowStatus::Running);
    assert_eq!(running.spaces[0].sessions[0].id, id);
    assert!(matches!(
        &running.tasks[0].message,
        sidebar_events::Message::Project(sidebar_events::ProjectMessage::OpenProjectSessionPressed(path, _)) if path == directory
    ));
    assert!(app.workspace_state.project_sessions.is_empty());

    app.get_session_runtime_mut(id).request_lifecycle.is_requesting = false;
    assert!(work_sidebar::model(&app).tasks.is_empty());

    app.get_session_runtime_mut(id).request_lifecycle.is_requesting = true;
    app.workspace_state.project_sessions.insert(path.into(), vec![session(id, "Generated title", directory, 20)]);
    let published = work_sidebar::model(&app);
    assert_eq!(published.task_total, 1);
    assert_eq!(published.tasks[0].id, id);
    assert!(!published.tasks[0].details.pending);
}




#[test]
fn work_sidebar_projects_runtime_status_for_main_tasks_only() {
    let mut app = App::new().0;
    app.workspace_state.recent_projects = vec!["/workspace/alpha".into()];
    app.workspace_state.project_sessions.insert(
        "/workspace/alpha".into(),
        vec![
            session("idle", "空闲任务", "/workspace/alpha", 10),
            session("running", "运行任务", "/workspace/alpha", 30),
            child_session("running-child", "running", "运行中的子任务", "/workspace/alpha", 40),
        ],
    );
    app.navigation_workspace.work_expanded_spaces.insert("/workspace/alpha".into());
    app.get_session_runtime_mut("running").request_lifecycle.is_requesting = true;
    app.get_session_runtime_mut("running-child").request_lifecycle.is_requesting = true;

    let model = work_sidebar::model(&app);

    assert_eq!(
        model.tasks.iter().map(|task| task.id.as_str()).collect::<Vec<_>>(),
        ["running", "idle"]
    );
    assert_eq!(model.tasks[0].status, super::super::components::SessionRowStatus::Running);
    assert_eq!(model.tasks[1].status, super::super::components::SessionRowStatus::Idle);
    assert_eq!(
        model.spaces[0].sessions.iter().map(|session| session.id.as_str()).collect::<Vec<_>>(),
        ["running", "idle"]
    );
    assert_eq!(
        model.spaces[0].sessions[0].status,
        super::super::components::SessionRowStatus::Running
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn work_sidebar_task_context_menu_routes_session_id_and_pointer_position() {
    let renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .expect("tiny-skia headless renderer should be available");
    let app = App::new().0;
    let content = iced::widget::container(iced::widget::text("中文任务")).into();
    let mut task = work_sidebar::task_session_context_menu(&app, "session-42".into(), content);
    let messages = right_click(&mut task, &renderer, Point::new(19.0, 13.0));

    assert!(matches!(
        messages.as_slice(),
        [Message::Project(__inner)]
            if matches!(__inner.as_ref(), ProjectMessage::SessionRightClicked(id, x, y) if id == "session-42" && *x == 19.0 && *y == 13.0)));
}

#[tokio::test(flavor = "multi_thread")]
async fn shared_session_row_draws_right_details_and_routes_hover_actions() {
    use super::super::components::{SessionRowDetails, SessionRowStatus, session_row};
    use session_info::Summary;

    let mut renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .expect("tiny-skia headless renderer should be available");
    let app = App::new().0;
    let mut info =
        session("hovered", "完整中文标题\n侧栏只显示一行", "/项目/工作区", 1_790_000_000_000);
    info.summary = Some(Summary { additions: 12, deletions: 4, files: 2, diffs: None });
    let details = SessionRowDetails::new(&info, "示例项目".into());
    let mut element = session_row(
        &app,
        &info.id,
        &details,
        SessionRowStatus::Running,
        Message::Project(Box::new(ProjectMessage::OpenProjectSessionPressed(
            info.directory.clone(),
            info.id.clone(),
        ))),
    );
    let mut tree = Tree::new(element.as_widget());
    let limits = layout::Limits::new(Size::ZERO, Size::new(280.0, 400.0));
    let node = element.as_widget_mut().layout(&mut tree, &renderer, &limits);
    assert_eq!(node.bounds().height, 30.0);
    let layout = Layout::new(&node);
    let viewport = Rectangle::with_size(Size::new(900.0, 400.0));
    let center = node.bounds().center();
    let cursor = mouse::Cursor::Available(center);
    let mut messages = Vec::new();
    for event in [
        Event::Mouse(mouse::Event::CursorMoved { position: center }),
        Event::Window(iced::window::Event::RedrawRequested(web_time::Instant::now())),
    ] {
        element.as_widget_mut().update(
            &mut tree,
            &event,
            layout,
            cursor,
            &renderer,
            &mut clipboard::Null,
            &mut Shell::new(&mut messages),
            &viewport,
        );
        if matches!(event, Event::Mouse(_)) {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        }
    }
    assert!(messages.is_empty());

    for theme in [Theme::Light, Theme::Dark] {
        element.as_widget().draw(
            &tree,
            &mut renderer,
            &theme,
            &renderer::Style::default(),
            layout,
            cursor,
            &viewport,
        );
        let mut overlay = element
            .as_widget_mut()
            .overlay(&mut tree, layout, &renderer, &viewport, Vector::ZERO)
            .expect("session details should open while hovering");
        let panel = overlay.as_overlay_mut();
        let panel_node = panel.layout(&renderer, viewport.size());
        assert!(panel_node.children()[0].bounds().x >= node.bounds().width);
        panel.draw(
            &mut renderer,
            &theme,
            &renderer::Style::default(),
            Layout::new(&panel_node),
            cursor,
        );
    }

    let action_position = |x| Point::new(x, center.y);
    let pin = click_at(&mut element, &mut tree, &renderer, layout, action_position(206.0));
    assert!(matches!(
        pin.as_slice(),
        [Message::Project(__inner)]
            if matches!(__inner.as_ref(), ProjectMessage::SessionPinPressed(project, id, true) if project == &info.project_id && id == &info.id)));
    let archive = click_at(&mut element, &mut tree, &renderer, layout, action_position(229.0));
    assert!(matches!(
        archive.as_slice(),
        [Message::Project(__inner)] if matches!(__inner.as_ref(), ProjectMessage::SessionArchivePressed(id) if id == &info.id)));
    let open = click_at(&mut element, &mut tree, &renderer, layout, center);
    assert!(matches!(
        open.as_slice(),
        [Message::Project(__inner)]
            if matches!(__inner.as_ref(), ProjectMessage::OpenProjectSessionPressed(directory, id) if directory == &info.directory && id == &info.id)));
}

#[tokio::test(flavor = "multi_thread")]
async fn shared_session_row_renders_pin_without_hover_in_both_themes() {
    use super::super::components::{SessionRowDetails, SessionRowStatus, session_row};
    use iced::advanced::Renderer as _;

    let mut renderer = iced::Renderer::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
        .await
        .expect("tiny-skia headless renderer should be available");
    let mut app = App::new().0;
    let info = session("pin-render", "        中文会话标题", "/workspace/project", 10);
    let key = (info.project_id.clone(), info.id.clone());
    app.session_ui_projection.pinned.remove(&key);
    let details = SessionRowDetails::new(&info, "示例项目".into());
    let open = Message::Project(Box::new(ProjectMessage::OpenProjectSessionPressed(
        info.directory.clone(),
        info.id.clone(),
    )));
    let viewport = Rectangle::with_size(Size::new(240.0, 30.0));
    let limits = layout::Limits::new(Size::ZERO, viewport.size());
    for pinned in [false, true] {
        if pinned {
            app.session_ui_projection.pinned.insert(key.clone());
        }
        let mut row = session_row(&app, &info.id, &details, SessionRowStatus::Idle, open.clone());
        let mut tree = Tree::new(row.as_widget());
        let node = row.as_widget_mut().layout(&mut tree, &renderer, &limits);
        for theme in [Theme::Light, Theme::Dark] {
            renderer.reset(viewport);
            row.as_widget().draw(
                &tree,
                &mut renderer,
                &theme,
                &renderer::Style::default(),
                Layout::new(&node),
                mouse::Cursor::Unavailable,
                &viewport,
            );
            let pixels = renderer.screenshot(Size::new(240, 30), 1.0, theme.palette().background);
            let pin_pixel = (14 * 240 + 14) * 4;
            assert_eq!(&pixels[pin_pixel..pin_pixel + 4] != &pixels[..4], pinned);
        }
    }
}



#[test]
fn work_sidebar_navigation_routes_project_actions() {
    assert!(matches!(
        work_sidebar::project_navigation_message(),
        Message::View(__inner)
     if matches!(__inner.as_ref(), ViewMessage::OpenProjects)));
    assert!(matches!(
        work_sidebar::project_create_message(),
        Message::View(__inner)
     if matches!(__inner.as_ref(), ViewMessage::ProjectFileNewProject)));
}


#[test]
fn work_sidebar_filters_sessions_by_runtime_status() {
    let mut app = App::new().0;
    let now = runtime_time::now_ms();
    app.workspace_state.recent_projects = vec!["/workspace/alpha".into()];
    app.workspace_state.project_sessions.insert(
        "/workspace/alpha".into(),
        vec![
            session("running", "进行中的任务", "/workspace/alpha", now),
            session("completed", "已完成的任务", "/workspace/alpha", now),
        ],
    );
    app.get_session_runtime_mut("running").request_lifecycle.is_requesting = true;

    app.navigation_sidebar.work_sidebar_filter_status = WorkSidebarFilterStatus::InProgress;
    let running = work_sidebar::model(&app);
    assert_eq!(
        running
            .tasks
            .iter()
            .map(|task| match &task.message {
                sidebar_events::Message::Project(sidebar_events::ProjectMessage::OpenProjectSessionPressed(_, id)) => id.as_str(),
                _ => panic!("task should use the existing project session open message"),
            })
            .collect::<Vec<_>>(),
        ["running"]
    );

    app.navigation_sidebar.work_sidebar_filter_status = WorkSidebarFilterStatus::Completed;
    let completed = work_sidebar::model(&app);
    assert_eq!(
        completed
            .tasks
            .iter()
            .map(|task| match &task.message {
                sidebar_events::Message::Project(sidebar_events::ProjectMessage::OpenProjectSessionPressed(_, id)) => id.as_str(),
                _ => panic!("task should use the existing project session open message"),
            })
            .collect::<Vec<_>>(),
        ["completed"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn work_sidebar_routes_shiju_entries_and_expert_hub_separately() {
    let renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .expect("tiny-skia headless renderer should be available");

    let mut shiju_apps = work_sidebar::shiju_apps_button(crate::app::i18n::I18n::new(
        config_ui::DesktopLocale::SimplifiedChinese,
    ));
    let mut shiju_messages = click(&mut shiju_apps, &renderer);
    assert_eq!(shiju_messages.len(), 1);
    assert!(matches!(shiju_messages.remove(0), Message::ShijuApps(__inner) if matches!(__inner.as_ref(), ShijuAppsMessage::Open)));

    let mut shiju_skills = work_sidebar::shiju_skills_button(crate::app::i18n::I18n::new(
        config_ui::DesktopLocale::SimplifiedChinese,
    ));
    let mut skill_messages = click(&mut shiju_skills, &renderer);
    assert_eq!(skill_messages.len(), 1);
    assert!(matches!(
        skill_messages.remove(0),
        Message::SkillHub(__inner)
     if matches!(__inner.as_ref(), SkillHubMessage::OpenShijuSkills)));

    let mut expert_hub = work_sidebar::expert_hub_button(crate::app::i18n::I18n::new(
        config_ui::DesktopLocale::SimplifiedChinese,
    ));
    let mut expert_messages = click(&mut expert_hub, &renderer);
    assert_eq!(expert_messages.len(), 1);
    assert!(matches!(expert_messages.remove(0), Message::SkillHub(__inner) if matches!(__inner.as_ref(), SkillHubMessage::Open)));
}

#[test]
fn work_sidebar_refresh_message_deduplicates_recent_projects() {
    let mut app = App::new().0;
    app.workspace_state.recent_projects =
        vec!["/workspace/alpha".into(), "/workspace/beta".into(), "/workspace/alpha".into()];

    let Message::Batch(refreshes) = work_sidebar::refresh_all_message(&app) else {
        panic!("refresh helper should batch project session loads");
    };
    assert_eq!(refreshes.len(), 2);
    assert!(matches!(
        refreshes.first(),
        Some(Message::Project(__inner))
            if matches!(__inner.as_ref(), ProjectMessage::ProjectLoadSessions(path) if path == "/workspace/alpha")));
    assert!(matches!(
        refreshes.get(1),
        Some(Message::Project(__inner))
            if matches!(__inner.as_ref(), ProjectMessage::ProjectLoadSessions(path) if path == "/workspace/beta")));
}

#[tokio::test(flavor = "multi_thread")]
async fn work_sidebar_refreshes_sessions_for_every_space() {
    let renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .expect("tiny-skia headless renderer should be available");
    let mut app = App::new().0;
    app.workspace_state.recent_projects = vec!["/workspace/alpha".into(), "/workspace/beta".into()];
    let mut button = work_sidebar::refresh_all_control(&app);
    let mut messages = click(&mut button, &renderer);
    assert_eq!(messages.len(), 1);
    let Message::Batch(refreshes) = messages.remove(0) else {
        panic!("refresh control should batch every space refresh");
    };
    assert_eq!(refreshes.len(), 2);
    assert!(matches!(
        refreshes.first(),
        Some(Message::Project(__inner))
            if matches!(__inner.as_ref(), ProjectMessage::ProjectLoadSessions(path) if path == "/workspace/alpha")));
    assert!(matches!(
        refreshes.get(1),
        Some(Message::Project(__inner))
            if matches!(__inner.as_ref(), ProjectMessage::ProjectLoadSessions(path) if path == "/workspace/beta")));
}

#[tokio::test(flavor = "multi_thread")]
async fn work_sidebar_current_project_above_new_task_has_refresh_and_tools_buttons() {
    let mut renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .expect("tiny-skia headless renderer should be available");
    let mut app = App::new().0;
    let active = "/工作区/一个路径很长的项目/子目录/当前项目";
    app.workspace_state.recent_projects = vec!["/workspace/other".into(), active.into()];
    app.workspace_state.recent_projects_edits = vec!["Other project".into(), "自定义项目名称".into()];
    app.navigation_tabs.project_path = Some(active.into());
    app.layout_drag.work_sidebar_width = 220.0;

    for (collapsed, tab, theme) in
        [(false, WorkSidebarTab::Tasks, Theme::Light), (true, WorkSidebarTab::Spaces, Theme::Dark)]
    {
        app.navigation_sidebar.work_sidebar_collapsed = collapsed;
        app.navigation_sidebar.work_sidebar_tab = tab;
        let mut sidebar = work_sidebar::view(&app);
        draw(&mut sidebar, &mut renderer, &theme);

        let mut tree = Tree::new(sidebar.as_widget());
        let limits = layout::Limits::new(Size::ZERO, VIEWPORT);
        let node = sidebar.as_widget_mut().layout(&mut tree, &renderer, &limits);
        let layout = Layout::new(&node);
        let navigation = layout.child(1).child(0).child(0);
        let card_index = usize::from(!collapsed);
        let card = navigation.child(card_index);
        let new_task = navigation.child(card_index + 1);
        let new_task = if collapsed { new_task } else { new_task.child(0) };
        assert!(card.bounds().y + card.bounds().height <= new_task.bounds().y);
        assert!(matches!(
            click_at(&mut sidebar, &mut tree, &renderer, layout, new_task.bounds().center())
                .as_slice(),
            [Message::View(__inner)]
         if matches!(__inner.as_ref(), ViewMessage::ProjectFileNewSession)));
        let controls = card.child(0).child(0).child(1);
        assert_eq!(controls.children().count(), 2);
        let refresh = controls.child(0).bounds().center();
        let refresh = click_at(&mut sidebar, &mut tree, &renderer, layout, refresh);
        assert!(matches!(
            refresh.as_slice(),
            [Message::Project(__inner)] if matches!(__inner.as_ref(), ProjectMessage::ProjectLoadSessions(path) if path == active)));

        let tools = controls.child(1).bounds().center();
        let viewport = Rectangle::with_size(VIEWPORT);
        let messages = click_at(&mut sidebar, &mut tree, &renderer, layout, tools);
        let [Message::Project(open_box)] = messages.as_slice() else {
            panic!("clicking the second button should open the project menu");
        };
        let open @ ProjectMessage::CurrentProjectMenuToggled(path) = open_box.as_ref() else {
            panic!("clicking the second button should open the project menu");
        };
        assert_eq!(path, active);
        drop(sidebar);
        let _ = crate::app::message::project::update(&mut app, open.clone());

        let mut sidebar = work_sidebar::view(&app);
        let mut tree = Tree::new(sidebar.as_widget());
        let node = sidebar.as_widget_mut().layout(&mut tree, &renderer, &limits);
        let mut overlay = sidebar
            .as_widget_mut()
            .overlay(&mut tree, Layout::new(&node), &renderer, &viewport, Vector::ZERO)
            .expect("the second button opens the project menu");
        let menu = overlay.as_overlay_mut();
        let node = menu.layout(&renderer, VIEWPORT);
        let layout = Layout::new(&node);
        let mut panel = layout;
        while panel.bounds().width == VIEWPORT.width {
            panel = panel.child(0);
        }
        let rows = panel.child(0);
        assert_eq!(rows.children().count(), 5, "four actions and a separator");
        let mut actions = Vec::new();
        for index in [0, 2, 3, 4] {
            let cursor = mouse::Cursor::Available(rows.child(index).bounds().center());
            for event in [
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            ] {
                menu.update(
                    &event,
                    layout,
                    cursor,
                    &renderer,
                    &mut clipboard::Null,
                    &mut Shell::new(&mut actions),
                );
            }
        }
        let [
            Message::Project(edit_box),
            Message::Project(copy_box),
            Message::Project(reveal_box),
            Message::Project(remove_box),
        ] = actions.as_slice()
        else {
            panic!("unexpected project menu actions");
        };
        let (
            edit @ ProjectMessage::ProjectEditOpened(edit_path),
            copy @ ProjectMessage::ProjectCopyPathPressed(copy_path),
            reveal @ ProjectMessage::RecentRevealPressed(reveal_path),
            ProjectMessage::RecentRemovePressed(remove_path),
        ) = (edit_box.as_ref(), copy_box.as_ref(), reveal_box.as_ref(), remove_box.as_ref())
        else {
            panic!("unexpected project menu actions");
        };
        assert_eq!([edit_path, copy_path, reveal_path, remove_path], [active; 4]);
        drop(overlay);
        drop(sidebar);
        let _ = crate::app::message::project::update(&mut app, copy.clone());
        assert!(app.navigation_mode.work_current_project_menu.is_none());
        let _ = crate::app::message::project::update(&mut app, open.clone());
        let _ = crate::app::message::project::update(&mut app, reveal.clone());
        assert!(app.navigation_mode.work_current_project_menu.is_none());
        let _ = crate::app::message::project::update(&mut app, open.clone());
        let _ = crate::app::message::project::update(&mut app, edit.clone());
        assert!(app.navigation_mode.work_current_project_menu.is_none());
        assert_eq!(app.project_editor.project_edit_path.as_deref(), Some(active));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn work_sidebar_task_pool_control_opens_main_tab() {
    let renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .expect("tiny-skia headless renderer should be available");
    let mut app = App::new().0;
    let path = std::env::current_dir().unwrap().to_string_lossy().into_owned();
    let _ = app.navigation_tabs.begin_project(&path);
    app.navigation_tabs.screen = crate::app::Screen::Project;
    let mut button = work_sidebar::task_pool_control(&app);
    let messages = click(&mut button, &renderer);

    assert!(matches!(
        messages.as_slice(),
        [Message::TaskBoard(__inner)]
     if matches!(__inner.as_ref(), crate::app::message::TaskBoardMessage::OpenBoardTab)));
    for message in messages {
        let _ = app.update(message);
    }
    assert_eq!(app.navigation_tabs.screen, crate::app::Screen::TaskBoard);
    assert_eq!(
        app.navigation_tabs.active_tab_id.as_deref(),
        Some(crate::app::message::task_board::TAB_ID)
    );
    assert_eq!(app.navigation_tabs.project_path.as_deref(), Some(path.as_str()));
}



#[tokio::test(flavor = "multi_thread")]
async fn work_sidebar_collapsed_keeps_session_list_and_one_new_task() {
    let mut renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .expect("tiny-skia headless renderer should be available");
    let mut app = App::new().0;
    app.navigation_sidebar.work_sidebar_collapsed = true;
    app.general_settings.desktop_locale = config_ui::DesktopLocale::SimplifiedChinese;
    let project_path = "/workspace/project";
    app.navigation_tabs.project_path = Some(project_path.into());
    app.workspace_state.recent_projects = vec![project_path.into()];
    app.workspace_state.project_sessions
        .insert(project_path.into(), vec![session("existing", "现有任务", project_path, 30)]);
    let mut sidebar = work_sidebar::view(&app);
    let size = Size::new(680.0, 800.0);
    let limits = layout::Limits::new(Size::ZERO, size);
    let mut tree = Tree::new(sidebar.as_widget());
    let node = sidebar.as_widget_mut().layout(&mut tree, &renderer, &limits);

    let root = Layout::new(&node);
    let rail = root.child(0).child(0);
    let sessions = root.child(1).child(0);
    assert_eq!(root.child(1).bounds().width, app.layout_drag.work_sidebar_width);
    assert_eq!(sessions.children().count(), 3, "navigation, tabs, and session list");
    let controls = rail.children();
    let mut actions = controls.map(|control| {
        click_at(&mut sidebar, &mut tree, &renderer, root, control.bounds().center())
    });
    assert!(matches!(
        actions.next().unwrap().as_slice(),
        [Message::View(__inner)]
     if matches!(__inner.as_ref(), ViewMessage::WorkProjectHome)));
    assert!(matches!(
        actions.next().unwrap().as_slice(),
        [Message::View(__inner)]
     if matches!(__inner.as_ref(), ViewMessage::OpenAgentManagement(None))));
    let remaining: Vec<_> = actions.flatten().collect();
    assert!(
        !remaining
            .iter()
            .any(|message| matches!(message, Message::View(__inner) if matches!(__inner.as_ref(), ViewMessage::ProjectFileNewSession)))
    );
    assert!(
        remaining
            .iter()
            .any(|message| matches!(message, Message::View(__inner) if matches!(__inner.as_ref(), ViewMessage::WorkSidebarMoreOpened)))
    );
    let click = |sidebar: &mut iced::Element<'_, Message>, tree: &mut Tree, target: Layout<'_>| {
        click_at(sidebar, tree, &renderer, root, target.bounds().center())
    };
    assert!(matches!(
        click(&mut sidebar, &mut tree, sessions.child(0).child(1)).as_slice(),
        [Message::View(__inner)]
     if matches!(__inner.as_ref(), ViewMessage::ProjectFileNewSession)));
    assert!(matches!(
        click(&mut sidebar, &mut tree, sessions.child(1).child(1)).as_slice(),
        [Message::View(__inner)]
     if matches!(__inner.as_ref(), ViewMessage::WorkSidebarTabSelected(WorkSidebarTab::Spaces))));
    let task_list = sessions.child(2).child(0).child(0);
    let group_header = task_list.child(0);
    let task = task_list.child(1);
    assert_eq!(group_header.bounds().x, task.bounds().x);
    assert!(matches!(
        click(&mut sidebar, &mut tree, group_header).as_slice(),
        [Message::View(__inner)]
     if matches!(__inner.as_ref(), ViewMessage::WorkTaskGroupToggled(TaskStatusGroup::Completed))));
    assert!(click(&mut sidebar, &mut tree, task).iter().any(|message| matches!(
        message,
        Message::Project(project)
            if matches!(
                project.as_ref(),
                ProjectMessage::OpenProjectSessionPressed(path, id)
                    if path == project_path && id == "existing"
            )
    )));
    let trigger = rail.child(3).bounds();
    let position = trigger.center();
    let viewport = Rectangle::with_size(size);
    let mut clipboard = clipboard::Null;
    let mut messages = Vec::new();
    sidebar.as_widget_mut().update(
        &mut tree,
        &Event::Mouse(mouse::Event::CursorMoved { position }),
        root,
        mouse::Cursor::Available(position),
        &renderer,
        &mut clipboard,
        &mut Shell::new(&mut messages),
        &viewport,
    );
    let [Message::View(view_box)] = messages.as_slice() else {
        panic!("hovering the collapsed More control should open its menu");
    };
    let message @ ViewMessage::WorkSidebarMoreOpened = view_box.as_ref() else {
        panic!("hovering the collapsed More control should open its menu");
    };
    drop(sidebar);
    let _ = crate::app::message::view::update(&mut app, message.clone());

    app.workspace_state.new_session_creating = true;
    let mut sidebar = work_sidebar::view(&app);
    let mut tree = Tree::new(sidebar.as_widget());
    let node = sidebar.as_widget_mut().layout(&mut tree, &renderer, &limits);
    let root = Layout::new(&node);
    let new_task = root.child(1).child(0).child(0).child(1).bounds().center();

    let mut overlay = sidebar
        .as_widget_mut()
        .overlay(&mut tree, root, &renderer, &viewport, Vector::ZERO)
        .unwrap();
    let menu = overlay.as_overlay_mut();
    let menu_node = menu.layout(&renderer, size);
    let menu_layout = Layout::new(&menu_node);
    let mut panel = menu_layout;
    while panel.bounds().width == size.width {
        panel = panel.child(0);
    }
    let bounds = panel.bounds();
    let rows = panel.child(0).child(0).child(1);
    let longest_row = rows.child(4).child(0);
    let icon = longest_row.child(0).bounds();
    let label = longest_row.child(1).bounds();
    let left_inset = icon.x - bounds.x;
    let right_inset = bounds.x + bounds.width - label.x - label.width;
    assert!(bounds.width < 336.0);
    assert!(left_inset > 0.0 && (left_inset - right_inset).abs() < 0.1);
    assert_eq!(rows.child(0).bounds().width, rows.bounds().width);
    for theme in [Theme::Light, Theme::Dark] {
        menu.draw(
            &mut renderer,
            &theme,
            &renderer::Style::default(),
            menu_layout,
            mouse::Cursor::Unavailable,
        );
    }
    let gap = Point::new((trigger.x + trigger.width + bounds.x) / 2.0, trigger.center().y);
    let mut move_over_menu = |position| {
        let mut messages = Vec::new();
        menu.update(
            &Event::Mouse(mouse::Event::CursorMoved { position }),
            menu_layout,
            mouse::Cursor::Available(position),
            &renderer,
            &mut clipboard,
            &mut Shell::new(&mut messages),
        );
        messages
    };
    assert!(move_over_menu(gap).is_empty());
    assert!(move_over_menu(bounds.center()).is_empty());
    assert!(matches!(
        move_over_menu(Point::new(0.0, 0.0)).as_slice(),
        [Message::View(__inner)]
     if matches!(__inner.as_ref(), ViewMessage::WorkSidebarMoreClosed)));
    drop(overlay);
    assert!(click_at(&mut sidebar, &mut tree, &renderer, root, new_task).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn work_sidebar_draws_dark_chinese_without_monospace_panic() {
    let mut renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .expect("tiny-skia headless renderer should be available");
    let mut app = App::new().0;
    app.workspace_state.recent_projects = vec!["/workspace/chinese".into()];
    app.workspace_state.recent_projects_edits = vec!["中文空间".into()];
    app.workspace_state.project_sessions.insert(
        "/workspace/chinese".into(),
        vec![session("cn", "中文任务标题\r\n下一步", "/workspace/chinese", 30)],
    );
    app.get_session_runtime_mut("cn").request_lifecycle.is_requesting = true;
    app.navigation_sidebar.work_sidebar_more_open = true;
    app.workspace_state.session_menu_id = Some("cn".into());
    app.workspace_state.session_menu_anchor = Some(Point::new(120.0, 180.0));
    let mut element = work_sidebar::view(&app);
    draw(&mut element, &mut renderer, &Theme::Dark);
    drop(element);

    app.navigation_sidebar.work_sidebar_more_open = false;
    app.navigation_sidebar.work_sidebar_tab = WorkSidebarTab::Spaces;
    app.status_animation_frame = 1;
    app.navigation_workspace.work_expanded_spaces.insert("/workspace/chinese".into());
    app.workspace_state.hovered_recent_project = Some("/workspace/chinese".into());
    app.workspace_state.project_tools_menu_path = Some("/workspace/chinese".into());
    let mut space_menu = work_sidebar::view(&app);
    draw(&mut space_menu, &mut renderer, &Theme::Dark);

    assert!(
        !include_str!("work_sidebar.rs").contains("Font::MONOSPACE"),
        "Chinese sidebar text must never use the monospace font"
    );
}

fn click(element: &mut iced::Element<'_, Message>, renderer: &iced::Renderer) -> Vec<Message> {
    let limits = layout::Limits::new(Size::ZERO, Size::new(280.0, 48.0));
    let mut tree = Tree::new(element.as_widget());
    let node = element.as_widget_mut().layout(&mut tree, renderer, &limits);
    click_at(element, &mut tree, renderer, Layout::new(&node), node.bounds().center())
}

fn click_at(
    element: &mut iced::Element<'_, Message>,
    tree: &mut Tree,
    renderer: &iced::Renderer,
    layout: Layout<'_>,
    point: Point,
) -> Vec<Message> {
    let cursor = mouse::Cursor::Available(point);
    let mut clipboard = clipboard::Null;
    let mut messages = Vec::new();

    for event in [
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
    ] {
        let mut shell = Shell::new(&mut messages);
        element.as_widget_mut().update(
            tree,
            &event,
            layout,
            cursor,
            renderer,
            &mut clipboard,
            &mut shell,
            &Rectangle::INFINITE,
        );
    }

    messages
}

fn right_click(
    element: &mut iced::Element<'_, Message>,
    renderer: &iced::Renderer,
    position: Point,
) -> Vec<Message> {
    let limits = layout::Limits::new(Size::ZERO, Size::new(280.0, 48.0));
    let mut tree = Tree::new(element.as_widget());
    let node = element.as_widget_mut().layout(&mut tree, renderer, &limits);
    let cursor = mouse::Cursor::Available(position);
    let mut clipboard = clipboard::Null;
    let mut messages = Vec::new();
    let mut shell = Shell::new(&mut messages);

    element.as_widget_mut().update(
        &mut tree,
        &Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)),
        Layout::new(&node),
        cursor,
        renderer,
        &mut clipboard,
        &mut shell,
        &Rectangle::INFINITE,
    );

    messages
}

fn draw(element: &mut iced::Element<'_, Message>, renderer: &mut iced::Renderer, theme: &Theme) {
    let limits = layout::Limits::new(Size::ZERO, VIEWPORT);
    let mut tree = Tree::new(element.as_widget());
    let node = element.as_widget_mut().layout(&mut tree, renderer, &limits);
    let viewport = Rectangle::with_size(VIEWPORT);

    element.as_widget().draw(
        &tree,
        renderer,
        theme,
        &renderer::Style::default(),
        Layout::new(&node),
        mouse::Cursor::Unavailable,
        &viewport,
    );
}

#[test]
fn work_sidebar_projection_reuses_scroll_snapshot_and_updates_after_session_change() {
    let mut app = App::new().0;
    app.workspace_state.recent_projects = vec!["/workspace".into()];
    app.workspace_state.project_sessions.insert("/workspace".into(), vec![session("old", "Old", "/workspace", 1)]);
    let first = work_sidebar::cached_model(&app);
    let _ =
        app.prepare_session_ui_projection(&Message::View(Box::new(ViewMessage::PointerMoved(20.0, 30.0))));
    let second = work_sidebar::cached_model(&app);
    assert!(std::sync::Arc::ptr_eq(&first, &second));
    let frame = app.status_animation_frame;
    let tick = ViewMessage::ActivityAnimationTick;
    app.prepare_session_ui_projection(&Message::View(Box::new(tick.clone())));
    let _ = crate::app::message::view::update(&mut app, tick);
    assert_eq!(app.status_animation_frame, frame.wrapping_add(1));
    assert!(std::sync::Arc::ptr_eq(&first, &work_sidebar::cached_model(&app)));
    let event = ProjectMessage::ProjectSessionsLoaded(
        0,
        "/workspace".into(),
        Ok(vec![session("new", "New", "/workspace", 2)]),
    );
    app.prepare_session_ui_projection(&Message::Project(Box::new(event.clone())));
    let _ = crate::app::message::project::update(&mut app, event);
    let changed = work_sidebar::cached_model(&app);
    assert!(!std::sync::Arc::ptr_eq(&first, &changed));
    assert_eq!(changed.tasks[0].id, "new");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "explicit real-layout session open/scroll performance probe"]
async fn session_ui_projection_open_scroll_probe() {
    use crate::app::message::ChatMessage;
    use std::time::Instant;
    let mut renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .expect("headless renderer");
    let mut app = App::new().0;
    let path = "/workspace/probe";
    app.navigation_tabs.screen = crate::app::Screen::Project;
    app.navigation_mode.workspace_mode = crate::app::state::WorkspaceMode::Work;
    app.navigation_tabs.project_path = Some(path.into());
    app.workspace_state.recent_projects = vec![path.into()];
    app.session_state.active_session_id = Some("root".into());
    let mut sessions = vec![session("root", "中文会话", path, 1)];
    for index in 0..10_000 {
        let mut child =
            child_session(&format!("task-{index}"), "root", "中文历史任务", path, index + 2);
        child.slug = Info::visible_task_slug(&child.slug);
        sessions.push(child);
    }
    app.workspace_state.project_sessions.insert(path.into(), sessions);
    app.chat_view.chat = (0..80)
        .map(|index| crate::app::models::ChatMessage {
            role: if index % 2 == 0 {
                crate::app::models::ChatRole::User
            } else {
                crate::app::models::ChatRole::Assistant
            },
            content: "中文会话滚动验证，检查布局与绘制。\n".repeat(8),
            model: None,
            think_timing: Vec::new(),
            processing_timing: None,
        })
        .collect();
    app.rebuild_chat_message_estimated_heights();
    let started = Instant::now();
    let mut element = crate::app::views::project::view(&app);
    let limits = layout::Limits::new(Size::ZERO, Size::new(1200.0, 800.0));
    let mut tree = Tree::new(element.as_widget());
    let _ = element.as_widget_mut().layout(&mut tree, &renderer, &limits);
    drop(element);
    let open_ms = started.elapsed().as_secs_f64() * 1000.0;
    let sidebar_snapshot = app.session_ui_projection.sidebar.borrow().as_ref().unwrap().clone();
    let agents_snapshot =
        crate::app::components::input_panel::agent_sessions::cached_running_agent_sessions(&app);
    let mut frames = Vec::new();
    for step in 0..60 {
        let started = Instant::now();
        for event in [
            ChatMessage::ToolHover(1, 0),
            ChatMessage::ToolHoverLeave,
            ChatMessage::ThinkHover(1, 0),
            ChatMessage::ThinkHoverLeave,
            ChatMessage::MarkdownBlockEditorAction(
                1,
                0,
                0,
                iced::widget::text_editor::Action::SelectAll,
            ),
        ] {
            app.prepare_session_ui_projection(&Message::Chat(Box::new(event.clone())));
            let _ = crate::app::message::chat::update(&mut app, event);
        }
        let event = ChatMessage::ScrollChanged {
            offset_y: step as f32 / 60.0,
            absolute_offset_y: step as f32 * 30.0,
            viewport_h: 600.0,
        };
        app.prepare_session_ui_projection(&Message::Chat(Box::new(event.clone())));
        let _ = crate::app::message::chat::update(&mut app, event);
        let mut element = crate::app::views::project::view(&app);
        element.as_widget().diff(&mut tree);
        let node = element.as_widget_mut().layout(&mut tree, &renderer, &limits);
        element.as_widget().draw(
            &tree,
            &mut renderer,
            &Theme::Dark,
            &renderer::Style { text_color: iced::Color::WHITE },
            Layout::new(&node),
            mouse::Cursor::Unavailable,
            &Rectangle::with_size(Size::new(1200.0, 800.0)),
        );
        frames.push(started.elapsed().as_secs_f64() * 1000.0);
        assert!(std::sync::Arc::ptr_eq(
            app.session_ui_projection.sidebar.borrow().as_ref().unwrap(),
            &sidebar_snapshot,
        ));
        assert!(std::sync::Arc::ptr_eq(
            app.session_ui_projection.agent_sessions.borrow().as_ref().unwrap(),
            &agents_snapshot,
        ));
    }
    frames.sort_by(f64::total_cmp);
    println!(
        "SESSION_PROBE sessions=10001 messages=80 open_ms={open_ms:.3} scroll_p50_ms={:.3} scroll_p95_ms={:.3} scroll_max_ms={:.3}",
        frames[30], frames[57], frames[59]
    );
    assert!(app.session_ui_projection.sidebar.borrow().is_some());
    assert!(app.session_ui_projection.agent_sessions.borrow().is_some());
}

#[test]
fn browser_and_request_polling_reuse_sidebar_without_hiding_metadata_updates() {
    use crate::app::message::ChatMessage;
    let mut app = App::new().0;
    app.workspace_state.recent_projects = vec!["/workspace".into()];
    app.workspace_state.project_sessions
        .insert("/workspace".into(), vec![session("task", "Task", "/workspace", 1)]);
    app.session_state.active_session_id = Some("task".into());
    app.current_session_runtime_mut().request_lifecycle.is_requesting = true;
    let snapshot = work_sidebar::cached_model(&app);
    for _ in 0..30 {
        let tick = ViewMessage::WorkBrowserRuntimeTick;
        app.prepare_session_ui_projection(&Message::View(Box::new(tick.clone())));
        let _ = crate::app::message::view::update(&mut app, tick);
        let frame = app.current_session_runtime_ref().unwrap().request_lifecycle.submit_anim;
        for event in [
            ChatMessage::SubmitTick,
            ChatMessage::SessionSaveAck,
            ChatMessage::QuestionPollTick,
            ChatMessage::PermissionPollTick,
            ChatMessage::TodoPollTick,
            ChatMessage::QuestionListLoaded(Ok(Vec::new())),
            ChatMessage::PermissionListLoaded(Ok(Vec::new())),
        ] {
            app.prepare_session_ui_projection(&Message::Chat(Box::new(event.clone())));
            let _ = crate::app::message::chat::update(&mut app, event);
        }
        assert_eq!(app.current_session_runtime_ref().unwrap().request_lifecycle.submit_anim, (frame + 1) % 3);
        assert!(std::sync::Arc::ptr_eq(&snapshot, &work_sidebar::cached_model(&app)));
    }
    let event = ProjectMessage::ProjectSessionsLoaded(
        0,
        "/workspace".into(),
        Ok(vec![session("task", "Renamed", "/workspace", 2)]),
    );
    app.prepare_session_ui_projection(&Message::Project(Box::new(event.clone())));
    let _ = crate::app::message::project::update(&mut app, event);
    let changed = work_sidebar::cached_model(&app);
    assert!(!std::sync::Arc::ptr_eq(&snapshot, &changed));
    assert_eq!(changed.tasks[0].details.updated, 2);
}

#[test]
fn sidebar_navigation_hover_and_menus_reuse_session_projection() {
    let mut app = App::new().0;
    let snapshot = work_sidebar::cached_model(&app);
    for event in [
        ViewMessage::WorkSidebarProjectNavHovered(true),
        ViewMessage::WorkSidebarProjectNavHovered(false),
        ViewMessage::WorkSidebarFilterToggled,
        ViewMessage::WorkSidebarFilterClosed,
        ViewMessage::WorkSidebarMoreOpened,
        ViewMessage::WorkSidebarMoreClosed,
    ] {
        app.prepare_session_ui_projection(&Message::View(Box::new(event.clone())));
        let _ = crate::app::message::view::update(&mut app, event);
        assert!(std::sync::Arc::ptr_eq(&snapshot, &work_sidebar::cached_model(&app)));
    }
    assert!(!app.navigation_sidebar.work_sidebar_project_nav_hovered);
    assert!(!app.navigation_sidebar.work_sidebar_filter_open);
    assert!(!app.navigation_sidebar.work_sidebar_more_open);
}

#[test]
fn work_sidebar_groups_tasks_and_spaces_with_custom_sections_and_persists_collapse() {
    use crate::app::state::{CustomSectionTarget, SIDEBAR_CUSTOM_SECTIONS_PREF_KEY, TaskGroupKey};
    use desktop_navigation::panel::work_sidebar::TASK_STATUS_COLLAPSED_GROUPS_PREF_KEY;
    use desktop_navigation::panel::work_workspace::WORK_EXPANDED_SPACES_PREF_KEY;
    use work_sidebar::domain::SpaceGroupKey;

    let mut app = App::new().0;
    let alpha = "/workspace/alpha";
    let beta = "/workspace/beta";
    app.workspace_state.recent_projects = vec![alpha.into(), beta.into()];
    app.workspace_state.project_sessions.insert(
        alpha.into(),
        vec![
            session("pinned-running", "置顶执行中", alpha, 10),
            session("running", "正在执行任务", alpha, 20),
            session("unread", "待读取任务", alpha, 30),
            session("completed", "已完成任务", alpha, 40),
        ],
    );
    app.workspace_state.project_sessions.insert(
        beta.into(),
        vec![session("beta-done", "Beta 已完成", beta, 50)],
    );
    app.session_ui_projection.pinned.insert(("project".into(), "pinned-running".into()));
    app.get_session_runtime_mut("pinned-running").request_lifecycle.is_requesting = true;
    app.get_session_runtime_mut("running").request_lifecycle.is_requesting = true;
    app.get_session_runtime_mut("unread").has_unseen_success = true;

    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::WorkSpaceToggled(alpha.into()),
    );

    let initial = work_sidebar::model(&app);
    assert_eq!(
        initial.task_groups.iter().map(|group| group.key.clone()).collect::<Vec<_>>(),
        vec![
            TaskGroupKey::Status(TaskStatusGroup::Pinned),
            TaskGroupKey::Status(TaskStatusGroup::Running),
            TaskGroupKey::Status(TaskStatusGroup::Unread),
            TaskGroupKey::Status(TaskStatusGroup::Completed),
        ],
        "Pending group has 0 items and must be omitted; pinned running task stays in Pinned",
    );
    assert!(initial.task_groups.iter().all(|group| !group.collapsed));
    assert_eq!(initial.task_groups[0].items[0].id, "pinned-running");
    assert_eq!(
        initial.spaces[0].session_groups.iter().map(|group| group.key.clone()).collect::<Vec<_>>(),
        vec![
            TaskGroupKey::Status(TaskStatusGroup::Pinned),
            TaskGroupKey::Status(TaskStatusGroup::Running),
            TaskGroupKey::Status(TaskStatusGroup::Unread),
            TaskGroupKey::Status(TaskStatusGroup::Completed),
        ],
    );

    // Create an empty custom section ("空分区") and a populated custom section ("你好")
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::OpenCreateCustomSectionModal(None),
    );
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::CustomSectionModalNameChanged("空分区".into()),
    );
    let _ = crate::app::message::view::update(&mut app, ViewMessage::CustomSectionModalSubmitted);

    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::OpenCreateCustomSectionModal(Some(CustomSectionTarget::Session {
            project_id: "project".into(),
            session_id: "completed".into(),
        })),
    );
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::CustomSectionModalNameChanged("你好".into()),
    );
    let _ = crate::app::message::view::update(&mut app, ViewMessage::CustomSectionModalSubmitted);
    let populated_sec_id = app.navigation_sidebar.custom_sections.sections[1].id.clone();

    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::AssignProjectCustomSection {
            path: beta.into(),
            section_id: Some(populated_sec_id.clone()),
        },
    );

    let with_custom = work_sidebar::model(&app);
    assert_eq!(
        with_custom.task_groups.iter().map(|group| group.key.clone()).collect::<Vec<_>>(),
        vec![
            TaskGroupKey::Status(TaskStatusGroup::Pinned),
            TaskGroupKey::Custom {
                id: app.navigation_sidebar.custom_sections.sections[0].id.clone(),
                name: "空分区".into(),
            },
            TaskGroupKey::Custom { id: populated_sec_id.clone(), name: "你好".into() },
            TaskGroupKey::Status(TaskStatusGroup::Running),
            TaskGroupKey::Status(TaskStatusGroup::Unread),
            TaskGroupKey::Status(TaskStatusGroup::Completed),
        ],
    );
    assert!(with_custom.task_groups[1].items.is_empty());
    assert_eq!(with_custom.task_groups[2].items[0].id, "completed");
    assert_eq!(
        with_custom.space_groups.iter().map(|group| group.key.clone()).collect::<Vec<_>>(),
        vec![
            SpaceGroupKey::Custom {
                id: app.navigation_sidebar.custom_sections.sections[0].id.clone(),
                name: "空分区".into(),
            },
            SpaceGroupKey::Custom { id: populated_sec_id.clone(), name: "你好".into() },
            SpaceGroupKey::Projects,
        ],
    );

    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::WorkTaskGroupToggled(TaskStatusGroup::Completed),
    );
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::WorkSpaceTaskGroupToggled(alpha.into(), TaskStatusGroup::Unread),
    );

    let collapsed = work_sidebar::model(&app);
    let completed_group = collapsed
        .task_groups
        .iter()
        .find(|group| group.key == TaskGroupKey::Status(TaskStatusGroup::Completed))
        .expect("non-empty collapsed group header remains visible");
    assert!(completed_group.collapsed);
    assert!(completed_group.items.is_empty());
    assert_eq!(completed_group.total, 1);

    let space_unread = collapsed.spaces[0]
        .session_groups
        .iter()
        .find(|group| group.key == TaskGroupKey::Status(TaskStatusGroup::Unread))
        .expect("space unread group header remains visible when collapsed");
    assert!(space_unread.collapsed);
    assert!(space_unread.items.is_empty());

    let cfg = serde_json::json!({
        (TASK_STATUS_COLLAPSED_GROUPS_PREF_KEY): app.navigation_sidebar.collapsed_groups_json(),
        (WORK_EXPANDED_SPACES_PREF_KEY): app.navigation_workspace.expanded_spaces_json(),
        (SIDEBAR_CUSTOM_SECTIONS_PREF_KEY): app.navigation_sidebar.custom_sections.to_json(),
    });
    let mut restored = App::new().0;
    restored.apply_bootstrap_app_config(cfg);
    assert!(
        restored
            .navigation_sidebar
            .work_task_collapsed_groups
            .contains(&TaskStatusGroup::Completed)
    );
    assert!(
        restored
            .navigation_sidebar
            .work_space_collapsed_groups
            .get(alpha)
            .is_some_and(|groups| groups.contains(&TaskStatusGroup::Unread))
    );
    assert!(restored.navigation_workspace.work_expanded_spaces.contains(alpha));
    assert_eq!(restored.navigation_sidebar.custom_sections.sections.len(), 2);
    assert_eq!(
        restored.navigation_sidebar.custom_sections.section_id_for_session("completed"),
        Some(populated_sec_id.as_str())
    );
    assert_eq!(
        restored.navigation_sidebar.custom_sections.section_id_for_project(beta),
        Some(populated_sec_id.as_str())
    );
}

#[test]
fn custom_section_codex_actions_support_new_chat_placement_mark_read_archive_and_manual_sort() {
    use crate::app::state::{
        CustomSectionItemKind, CustomSectionSortMode, NewSessionPlacement, TaskGroupKey,
    };
    use desktop_workspace::project_order::view::DragEvent;

    let mut app = App::new().0;
    let alpha = "/workspace/alpha";
    app.workspace_state.recent_projects = vec![alpha.into()];
    app.navigation_tabs.project_path = Some(alpha.into());
    app.workspace_state.project_sessions.insert(
        alpha.into(),
        vec![
            session("s-old", "较早聊天", alpha, 10),
            session("s-new", "较新聊天", alpha, 30),
            session("s-outside", "分区外聊天", alpha, 50),
        ],
    );

    let sec_id = app
        .navigation_sidebar
        .custom_sections
        .create_section("你好")
        .expect("section created");
    app.navigation_sidebar.custom_sections.assign_session("s-old", Some(&sec_id));
    app.navigation_sidebar.custom_sections.assign_session("s-new", Some(&sec_id));
    app.get_session_runtime_mut("s-new").has_unseen_success = true;
    app.get_session_runtime_mut("s-outside").has_unseen_success = true;
    app.navigation_sidebar.custom_sections.collapsed_work_task_sections.insert(sec_id.clone());

    // 1. New chat in custom section expands collapsed section, opens draft, and assigns new session
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::CreateNewChatInSection {
            placement: NewSessionPlacement::CustomSection(sec_id.clone()),
            project_path: Some(alpha.into()),
        },
    );
    assert!(!app.navigation_sidebar.custom_sections.collapsed_work_task_sections.contains(&sec_id));
    assert_eq!(
        app.navigation_sidebar.pending_new_session_placement,
        Some(NewSessionPlacement::CustomSection(sec_id.clone()))
    );
    let created = session("s-created-in-sec", "在分区中新建", alpha, 40);
    let _ = crate::app::message::project::update(
        &mut app,
        ProjectMessage::SessionCreated(created),
    );
    assert!(app.navigation_sidebar.pending_new_session_placement.is_none());
    assert_eq!(
        app.navigation_sidebar.custom_sections.section_id_for_session("s-created-in-sec"),
        Some(sec_id.as_str())
    );

    // 2. New chat in Pinned pins the created session
    app.navigation_sidebar.work_task_collapsed_groups.insert(TaskStatusGroup::Pinned);
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::CreateNewChatInSection {
            placement: NewSessionPlacement::Pinned,
            project_path: Some(alpha.into()),
        },
    );
    assert!(!app.navigation_sidebar.work_task_collapsed_groups.contains(&TaskStatusGroup::Pinned));
    assert_eq!(
        app.navigation_sidebar.pending_new_session_placement,
        Some(NewSessionPlacement::Pinned)
    );
    let pinned_created = session("s-created-pinned", "置顶新建", alpha, 45);
    let _ = crate::app::message::project::update(
        &mut app,
        ProjectMessage::SessionCreated(pinned_created),
    );
    assert!(
        app.session_ui_projection
            .pinned
            .contains(&("project".to_owned(), "s-created-pinned".to_owned()))
    );

    // 3. Manual sort & drag reordering within custom section
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::SetCustomSectionSortMode(sec_id.clone(), CustomSectionSortMode::Manual),
    );
    let visible = vec![
        "s-created-in-sec".to_owned(),
        "s-new".to_owned(),
        "s-old".to_owned(),
    ];
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::CustomSectionDrag {
            scope: "work_tasks".into(),
            section_id: sec_id.clone(),
            kind: CustomSectionItemKind::Session,
            visible: visible.clone(),
            event: DragEvent::Start("s-old".into()),
        },
    );
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::CustomSectionDrag {
            scope: "work_tasks".into(),
            section_id: sec_id.clone(),
            kind: CustomSectionItemKind::Session,
            visible,
            event: DragEvent::Hover("s-created-in-sec".into()),
        },
    );
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::CustomSectionFinishDrag(DragEvent::Drop),
    );
    let sorted_model = work_sidebar::model(&app);
    let custom_group = sorted_model
        .task_groups
        .iter()
        .find(|g| matches!(&g.key, TaskGroupKey::Custom { id, .. } if id == &sec_id))
        .expect("custom group exists");
    assert_eq!(
        custom_group.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
        vec!["s-old", "s-created-in-sec", "s-new"]
    );
    assert!(custom_group.has_unread);

    // 4. Mark all as read clears unread inside the section without clearing outside section
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::MarkCustomSectionAllRead {
            section_id: sec_id.clone(),
            project_path: None,
        },
    );
    assert!(!app.get_session_runtime("s-new").has_unseen_success);
    assert!(app.get_session_runtime("s-outside").has_unseen_success);

    // 5. Archive chats opens confirmation modal first; cancelling keeps chats, confirming archives them
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::ArchiveCustomSectionChats {
            section_id: sec_id.clone(),
            project_path: None,
        },
    );
    assert_eq!(
        app.navigation_sidebar.custom_section_modal.as_ref().map(|modal| &modal.mode),
        Some(&crate::app::state::CustomSectionModalMode::ArchiveChats {
            section_id: sec_id.clone(),
            chat_count: 3,
            project_path: None,
        })
    );
    let before_confirm = work_sidebar::model(&app);
    let pending_group = before_confirm
        .task_groups
        .iter()
        .find(|g| matches!(&g.key, TaskGroupKey::Custom { id, .. } if id == &sec_id))
        .expect("custom group still has chats before confirmation");
    assert_eq!(pending_group.total, 3);

    let _ = crate::app::message::view::update(&mut app, ViewMessage::CustomSectionModalCancelled);
    assert!(app.navigation_sidebar.custom_section_modal.is_none());
    assert_eq!(
        work_sidebar::model(&app)
            .task_groups
            .iter()
            .find(|g| matches!(&g.key, TaskGroupKey::Custom { id, .. } if id == &sec_id))
            .expect("custom group remains after cancel")
            .total,
        3
    );

    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::ArchiveCustomSectionChats {
            section_id: sec_id.clone(),
            project_path: None,
        },
    );
    let _ = crate::app::message::view::update(&mut app, ViewMessage::CustomSectionModalSubmitted);
    assert!(app.navigation_sidebar.custom_section_modal.is_none());
    let after_archive = work_sidebar::model(&app);
    let archived_group = after_archive
        .task_groups
        .iter()
        .find(|g| matches!(&g.key, TaskGroupKey::Custom { id, .. } if id == &sec_id))
        .expect("empty custom section header still shown");
    assert!(archived_group.items.is_empty());
    assert_eq!(archived_group.total, 0);
    assert!(after_archive.tasks.iter().any(|t| t.id == "s-outside"));
    assert!(after_archive.tasks.iter().any(|t| t.id == "s-created-pinned"));

    // 6. Drag conversations across sections (unsectioned -> custom section -> pinned -> custom section)
    use desktop_workspace::views::project::components::custom_sections::{
        SECTION_HEADER_DROP_PREFIX, SPACE_GROUP_PINNED_KEY, SPACE_GROUP_UNSECTIONED_KEY,
    };
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::OpenCreateCustomSectionModal(None),
    );
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::CustomSectionModalNameChanged("高级分区".into()),
    );
    let _ = crate::app::message::view::update(&mut app, ViewMessage::CustomSectionModalSubmitted);
    let sec_advanced = app.navigation_sidebar.custom_sections.sections[1].id.clone();

    // Drag unsectioned "s-outside" onto collapsed/empty "高级分区" header
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::CustomSectionDrag {
            scope: "work_tasks".into(),
            section_id: SPACE_GROUP_UNSECTIONED_KEY.into(),
            kind: CustomSectionItemKind::Session,
            visible: vec!["s-outside".into()],
            event: DragEvent::Start("s-outside".into()),
        },
    );
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::CustomSectionDrag {
            scope: "work_tasks".into(),
            section_id: sec_advanced.clone(),
            kind: CustomSectionItemKind::Session,
            visible: Vec::new(),
            event: DragEvent::Hover(format!("{SECTION_HEADER_DROP_PREFIX}{sec_advanced}")),
        },
    );
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::CustomSectionFinishDrag(DragEvent::Drop),
    );
    assert_eq!(
        app.navigation_sidebar.custom_sections.section_id_for_session("s-outside"),
        Some(sec_advanced.as_str())
    );

    // Drag "s-outside" from "高级分区" onto "置顶" header -> unassigns custom section & pins session
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::CustomSectionDrag {
            scope: "work_tasks".into(),
            section_id: sec_advanced.clone(),
            kind: CustomSectionItemKind::Session,
            visible: vec!["s-outside".into()],
            event: DragEvent::Start("s-outside".into()),
        },
    );
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::CustomSectionDrag {
            scope: "work_tasks".into(),
            section_id: SPACE_GROUP_PINNED_KEY.into(),
            kind: CustomSectionItemKind::Session,
            visible: Vec::new(),
            event: DragEvent::Hover(format!("{SECTION_HEADER_DROP_PREFIX}{SPACE_GROUP_PINNED_KEY}")),
        },
    );
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::CustomSectionFinishDrag(DragEvent::Drop),
    );
    assert_eq!(
        app.navigation_sidebar.custom_sections.section_id_for_session("s-outside"),
        None
    );
    assert!(
        app.session_ui_projection
            .pinned
            .contains(&("project".to_owned(), "s-outside".to_owned()))
    );

    // Drag pinned "s-created-pinned" onto "高级分区" header -> unpins & assigns to "高级分区"
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::CustomSectionDrag {
            scope: "work_tasks".into(),
            section_id: SPACE_GROUP_PINNED_KEY.into(),
            kind: CustomSectionItemKind::Session,
            visible: vec!["s-created-pinned".into()],
            event: DragEvent::Start("s-created-pinned".into()),
        },
    );
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::CustomSectionDrag {
            scope: "work_tasks".into(),
            section_id: sec_advanced.clone(),
            kind: CustomSectionItemKind::Session,
            visible: Vec::new(),
            event: DragEvent::Hover(format!("{SECTION_HEADER_DROP_PREFIX}{sec_advanced}")),
        },
    );
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::CustomSectionFinishDrag(DragEvent::Drop),
    );
    assert!(
        !app.session_ui_projection
            .pinned
            .contains(&("project".to_owned(), "s-created-pinned".to_owned()))
    );
    assert_eq!(
        app.navigation_sidebar.custom_sections.section_id_for_session("s-created-pinned"),
        Some(sec_advanced.as_str())
    );
}

#[test]
fn sessions_with_pending_questions_or_permissions_group_under_needs_confirmation_and_filter() {
    use crate::app::message::ChatMessage;
    use crate::app::state::TaskGroupKey;

    let mut app = App::new().0;
    let alpha = "/workspace/alpha";
    app.workspace_state.recent_projects = vec![alpha.into()];
    app.workspace_state.project_sessions.insert(
        alpha.into(),
        vec![
            session("s-ask", "弹出问答会话", alpha, 30),
            session("s-run", "后台执行会话", alpha, 20),
            session("s-done", "已完成会话", alpha, 10),
        ],
    );
    app.get_session_runtime_mut("s-ask").request_lifecycle.is_requesting = true;
    app.get_session_runtime_mut("s-run").request_lifecycle.is_requesting = true;
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::WorkSpaceToggled(alpha.into()),
    );

    let before = work_sidebar::cached_model(&app);
    assert_eq!(
        before.task_groups.iter().map(|group| group.key.clone()).collect::<Vec<_>>(),
        vec![
            TaskGroupKey::Status(TaskStatusGroup::Running),
            TaskGroupKey::Status(TaskStatusGroup::Completed),
        ],
    );

    // 1. Question popup moves "s-ask" from Running into NeedsConfirmation and invalidates cache
    let question_req = question_types::Request {
        mcp_form: None,
        id: "q-1".into(),
        session_id: "s-ask".into(),
        questions: vec![question_types::Info {
            question: "是否继续部署？".into(),
            header: "部署确认".into(),
            options: vec![question_types::OptionInfo {
                label: "继续".into(),
                description: "确认执行".into(),
                preview: None,
            }],
            multiple: None,
            custom: None,
        }],
        tool: None,
    };
    let loaded = ChatMessage::QuestionListLoaded(Ok(vec![question_req]));
    app.prepare_session_ui_projection(&Message::Chat(Box::new(loaded.clone())));
    let _ = crate::app::message::chat::update(&mut app, loaded);

    let with_question = work_sidebar::cached_model(&app);
    assert!(!std::sync::Arc::ptr_eq(&before, &with_question));
    assert_eq!(
        with_question.task_groups.iter().map(|group| group.key.clone()).collect::<Vec<_>>(),
        vec![
            TaskGroupKey::Status(TaskStatusGroup::NeedsConfirmation),
            TaskGroupKey::Status(TaskStatusGroup::Running),
            TaskGroupKey::Status(TaskStatusGroup::Completed),
        ],
    );
    assert_eq!(with_question.task_groups[0].items[0].id, "s-ask");
    assert_eq!(
        with_question.task_groups[0].items[0].status,
        super::super::components::SessionRowStatus::NeedsConfirmation
    );
    assert_eq!(with_question.task_groups[1].items[0].id, "s-run");
    assert_eq!(
        with_question.spaces[0]
            .session_groups
            .iter()
            .map(|group| group.key.clone())
            .collect::<Vec<_>>(),
        vec![
            TaskGroupKey::Status(TaskStatusGroup::NeedsConfirmation),
            TaskGroupKey::Status(TaskStatusGroup::Running),
            TaskGroupKey::Status(TaskStatusGroup::Completed),
        ],
    );

    // 2. Status filter distinguishes NeedsConfirmation vs InProgress
    app.navigation_sidebar.work_sidebar_filter_status = WorkSidebarFilterStatus::NeedsConfirmation;
    let confirm_only = work_sidebar::model(&app);
    assert_eq!(confirm_only.tasks.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), vec!["s-ask"]);

    app.navigation_sidebar.work_sidebar_filter_status = WorkSidebarFilterStatus::InProgress;
    let running_only = work_sidebar::model(&app);
    assert_eq!(running_only.tasks.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), vec!["s-run"]);
    app.navigation_sidebar.work_sidebar_filter_status = WorkSidebarFilterStatus::All;

    // 3. Rejecting/submitting the question immediately returns "s-ask" to Running
    let _ = crate::app::message::chat::update(&mut app, ChatMessage::QuestionReject);
    let after_question = work_sidebar::cached_model(&app);
    assert_eq!(
        after_question.task_groups.iter().map(|group| group.key.clone()).collect::<Vec<_>>(),
        vec![
            TaskGroupKey::Status(TaskStatusGroup::Running),
            TaskGroupKey::Status(TaskStatusGroup::Completed),
        ],
    );

    // 4. Pending permission approval also places session into NeedsConfirmation until resolved
    let perm_req = gateway_interaction::PendingPermissionRequestDto {
        id: "perm-1".into(),
        session_id: "s-ask".into(),
        permission: "shell".into(),
        patterns: Vec::new(),
        metadata: serde_json::Map::new(),
        always: Vec::new(),
        tool: None,
    };
    let perm_loaded = ChatMessage::PermissionListLoaded(Ok(vec![perm_req]));
    app.prepare_session_ui_projection(&Message::Chat(Box::new(perm_loaded.clone())));
    let _ = crate::app::message::chat::update(&mut app, perm_loaded);
    let with_perm = work_sidebar::cached_model(&app);
    assert_eq!(
        with_perm.task_groups[0].key,
        TaskGroupKey::Status(TaskStatusGroup::NeedsConfirmation)
    );
    assert_eq!(with_perm.task_groups[0].items[0].id, "s-ask");

    let _ = crate::app::message::chat::update(&mut app, ChatMessage::PermissionReject);
    let after_perm = work_sidebar::cached_model(&app);
    assert_eq!(after_perm.task_groups[0].key, TaskGroupKey::Status(TaskStatusGroup::Running));
}

#[test]
fn builtin_status_sections_support_rename_manual_sort_mark_read_and_scoped_archive() {
    use crate::app::state::{
        CustomSectionItemKind, CustomSectionModalMode, CustomSectionSortMode, TaskGroupKey,
    };
    use desktop_workspace::project_order::view::DragEvent;
    use desktop_workspace::views::project::components::custom_sections::{
        STATUS_GROUP_COMPLETED_KEY, STATUS_GROUP_UNREAD_KEY,
    };

    let mut app = App::new().0;
    let alpha = "/workspace/alpha";
    let beta = "/workspace/beta";
    app.workspace_state.recent_projects = vec![alpha.into(), beta.into()];
    app.workspace_state.project_sessions.insert(
        alpha.into(),
        vec![
            session("done-old", "较早完成", alpha, 10),
            session("done-new", "最新完成", alpha, 30),
            session("unread-a", "待读取A", alpha, 40),
            session("custom-done", "自定义分区已完成", alpha, 50),
        ],
    );
    app.workspace_state.project_sessions.insert(
        beta.into(),
        vec![session("done-beta", "其他项目完成", beta, 20)],
    );
    app.get_session_runtime_mut("unread-a").has_unseen_success = true;
    let sec_id = app
        .navigation_sidebar
        .custom_sections
        .create_section("我的分区")
        .expect("custom section");
    app.navigation_sidebar.custom_sections.assign_session("custom-done", Some(&sec_id));

    // 1. Rename built-in Completed section
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::OpenRenameCustomSectionModal(STATUS_GROUP_COMPLETED_KEY.into()),
    );
    assert_eq!(
        app.navigation_sidebar.custom_section_modal.as_ref().map(|m| m.name.as_str()),
        Some("已完成")
    );
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::CustomSectionModalNameChanged("收件箱".into()),
    );
    let _ = crate::app::message::view::update(&mut app, ViewMessage::CustomSectionModalSubmitted);
    assert_eq!(
        app.navigation_sidebar
            .custom_sections
            .section_display_name(STATUS_GROUP_COMPLETED_KEY, "已完成"),
        "收件箱"
    );

    // 2. Manual sort & drag reorder inside Completed section
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::SetCustomSectionSortMode(
            STATUS_GROUP_COMPLETED_KEY.into(),
            CustomSectionSortMode::Manual,
        ),
    );
    let visible = vec!["done-new".into(), "done-beta".into(), "done-old".into()];
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::CustomSectionDrag {
            scope: "work_tasks".into(),
            section_id: STATUS_GROUP_COMPLETED_KEY.into(),
            kind: CustomSectionItemKind::Session,
            visible: visible.clone(),
            event: DragEvent::Start("done-old".into()),
        },
    );
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::CustomSectionDrag {
            scope: "work_tasks".into(),
            section_id: STATUS_GROUP_COMPLETED_KEY.into(),
            kind: CustomSectionItemKind::Session,
            visible,
            event: DragEvent::Hover("done-new".into()),
        },
    );
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::CustomSectionFinishDrag(DragEvent::Drop),
    );
    let sorted = work_sidebar::model(&app);
    let completed = sorted
        .task_groups
        .iter()
        .find(|g| g.key == TaskGroupKey::Status(TaskStatusGroup::Completed))
        .expect("completed group");
    assert_eq!(
        completed.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
        vec!["done-old", "done-new", "done-beta"]
    );

    // 3. Mark all as read on Unread section clears unread status
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::MarkCustomSectionAllRead {
            section_id: STATUS_GROUP_UNREAD_KEY.into(),
            project_path: None,
        },
    );
    assert!(!app.get_session_runtime("unread-a").has_unseen_success);

    // 4. Scoped archive on Completed for project alpha only archives alpha's unsectioned completed chats
    let _ = crate::app::message::view::update(
        &mut app,
        ViewMessage::ArchiveCustomSectionChats {
            section_id: STATUS_GROUP_COMPLETED_KEY.into(),
            project_path: Some(alpha.into()),
        },
    );
    assert_eq!(
        app.navigation_sidebar.custom_section_modal.as_ref().map(|m| (&m.mode, m.name.as_str())),
        Some((
            &CustomSectionModalMode::ArchiveChats {
                section_id: STATUS_GROUP_COMPLETED_KEY.into(),
                chat_count: 3,
                project_path: Some(alpha.into()),
            },
            "收件箱"
        ))
    );
    let _ = crate::app::message::view::update(&mut app, ViewMessage::CustomSectionModalSubmitted);
    let after_archive = work_sidebar::model(&app);
    assert!(after_archive.tasks.iter().any(|t| t.id == "done-beta"));
    assert!(after_archive.tasks.iter().any(|t| t.id == "custom-done"));
    assert!(!after_archive.tasks.iter().any(|t| t.id == "done-old"));
    assert!(!after_archive.tasks.iter().any(|t| t.id == "done-new"));
    assert!(!after_archive.tasks.iter().any(|t| t.id == "unread-a"));
}

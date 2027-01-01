use super::{App, Destination, Event, Message, Screen, ViewMessage, source_directory};
use crate::app::config::desktop_test_gateway::{set_gateway_port, temp_home};
use desktop_task_board::work_views::WorkProjectTab;

#[test]
fn switcher_orb_only_schedules_frames_while_expanded() {
    use super::orb::Orb;
    use iced::widget::canvas::Program;

    let now = iced::time::Instant::now();
    let event = iced::Event::Window(iced::window::Event::RedrawRequested(now));
    let bounds = iced::Rectangle::with_size(iced::Size::new(28.0, 28.0));
    let mut start = None;
    let mut orb = Orb { expanded: false };
    let cursor = iced::mouse::Cursor::Unavailable;
    assert!(orb.update(&mut start, &event, bounds, cursor).is_none());
    orb.expanded = true;
    assert!(orb.update(&mut start, &event, bounds, cursor).is_some());
    assert_eq!(start, Some(now));
    orb.expanded = false;
    assert!(orb.update(&mut start, &event, bounds, cursor).is_none());
    assert_eq!(start, None);
}

#[test]
fn switcher_animation_does_not_follow_focus_between_windows_on_the_same_screen() {
    use crate::app::state::window_state::MainWindowState;
    use crate::app::workbench_projects;

    let (mut app, _) = App::new();
    let first = iced::window::Id::unique();
    let second = iced::window::Id::unique();
    app.register_window_ids(first, None);
    app.navigation_tabs.screen = Screen::Home;
    let mut other = MainWindowState::for_new_window(&app);
    other.navigation_tabs.screen = Screen::Home;
    app.insert_secondary_window(second, other);
    let _ = workbench_projects::update(&mut app, Event::SwitcherExpanded(Screen::Home, true));
    assert!(super::expanded_in_window(&app));
    let _ = app.with_window_context(second, |app| {
        assert!(!super::expanded_in_window(app));
        let _ = workbench_projects::update(app, Event::SwitcherExpanded(Screen::Home, false));
    });
    assert!(super::expanded_in_window(&app));
    assert!(app.swap_in_window(second));
    assert!(!super::expanded_in_window(&app));
    super::close_if_hidden(&mut app);
    assert!(app.workbench_projects.switcher_screen.is_none());
}

#[test]
fn chat_can_switch_project_views_with_the_terminal_closed() {
    let (_lock, home, _environment) = temp_home();
    set_gateway_port(1);
    let project = tempfile::tempdir_in(home.path()).unwrap();
    let path = project.path().to_str().unwrap();
    let (mut app, _) = App::new();
    app.register_window_ids(iced::window::Id::unique(), None);
    let _ = app.open_project(path.to_owned());
    app.terminal.set_visible(false);
    let chat_tab = app.navigation_tabs.active_tab_id.clone().unwrap();

    for (target, screen) in
        [(Destination::Git, Screen::GitWorkbench), (Destination::Workbench, Screen::CliWorkbench)]
    {
        assert_eq!(source_directory(&app), Some(path));
        let _ =
            app.update(Message::WorkbenchProjects(Box::new(Event::SwitchSurface(Screen::Project, target))));
        assert_eq!(app.navigation_tabs.screen, screen);
        let _ = app.update(Message::View(Box::new(ViewMessage::TabSelected(chat_tab.clone()))));
        assert_eq!(app.navigation_tabs.screen, Screen::Project);
    }
}

#[test]
fn task_pool_opens_the_chat_projects_tasks_and_keeps_the_chat_session() {
    let (_lock, home, _environment) = temp_home();
    set_gateway_port(1);
    let previous = tempfile::tempdir_in(home.path()).unwrap();
    let current = tempfile::tempdir_in(home.path()).unwrap();
    let previous_path = previous.path().to_str().unwrap();
    let current_path = current.path().to_str().unwrap();
    let (mut app, _) = App::new();
    let _ = app.update(Message::TaskBoard(Box::new(super::TaskBoardMessage::OpenWorkProjectTasks(
        previous_path.to_owned(),
    ))));
    let _ = app.open_project(current_path.to_owned());
    app.session_state.active_session_id = Some("current-chat".into());
    app.select_terminal_project(previous_path.to_owned());
    app.terminal.set_visible(true);

    let _ = app.update(Message::WorkbenchProjects(Box::new(Event::SwitchSurface(
        Screen::Project,
        Destination::TaskBoard,
    ))));

    assert_eq!(app.navigation_tabs.screen, Screen::TaskBoard);
    assert_eq!(source_directory(&app), Some(current_path));
    assert_eq!(app.task_board.work_project.as_ref().unwrap().tab, WorkProjectTab::Tasks);
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("current-chat"));
}

#[test]
fn switcher_glass_styles_cover_elevated_dock_target_pills_and_backdrop() {
    use desktop_ui_controls::glass::{VisualQualityMode, resolve_glass_tokens};
    use iced::widget::button;
    use iced::{Background, Color, Theme};

    for theme in [Theme::Dark, Theme::Light] {
        let tokens = resolve_glass_tokens(&theme, None, VisualQualityMode::Ultra, false, false);
        let dock = super::switcher_dock_style(&tokens);
        assert_eq!(dock.border.width, 1.0);
        assert_eq!(dock.border.radius.top_left, super::DOCK_RADIUS);
        assert_eq!(dock.shadow, tokens.shadow_elevated);
        assert!(matches!(dock.background, Some(Background::Gradient(_))));

        let idle = super::target_glass_style(&tokens, &theme, button::Status::Active, false);
        let hovered = super::target_glass_style(&tokens, &theme, button::Status::Hovered, false);
        let active = super::target_glass_style(&tokens, &theme, button::Status::Active, true);
        assert_eq!(idle.border.color, tokens.hairline);
        assert_eq!(active.text_color, Color::WHITE);
        assert_ne!(hovered.border.color, idle.border.color);

        let backdrop = super::switcher_backdrop_style(&tokens);
        assert!(matches!(backdrop.background, Some(Background::Color(c)) if c.a > 0.0));

        let reduced = resolve_glass_tokens(
            &theme,
            None,
            VisualQualityMode::ReducedTransparency,
            false,
            false,
        );
        let reduced_backdrop = super::switcher_backdrop_style(&reduced);
        assert_eq!(reduced_backdrop.background, Some(Background::Color(Color::TRANSPARENT)));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn expanded_switcher_backdrop_blocks_clicks_and_scrolls_to_background() {
    use iced::advanced::{clipboard, renderer::Headless};
    use iced::widget::{Space, button, scrollable};
    use iced::{Event as IcedEvent, Font, Length, Pixels, Point, Renderer, Size, mouse};
    use iced_runtime::UserInterface;

    let mut renderer = <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
        .await
        .expect("tiny-skia headless renderer should be available");
    let (mut app, _) = App::new();
    let window = iced::window::Id::unique();
    app.register_window_ids(window, None);
    app.navigation_tabs.screen = Screen::Home;
    app.work_browser.window_focused = true;
    app.workbench_projects.switcher_screen = Some((window, Screen::Home));

    assert!(super::available(&app));
    assert!(super::expanded_in_window(&app));

    let behind = scrollable(
        button(Space::new().width(Length::Fill).height(Length::Fixed(1200.0)))
            .width(Length::Fill)
            .on_press(Message::View(Box::new(ViewMessage::OpenProjects))),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .on_scroll(|_| Message::View(Box::new(ViewMessage::OpenApps)));

    let view = super::with_switcher(&app, behind.into());
    let mut ui =
        UserInterface::build(view, Size::new(800.0, 600.0), Default::default(), &mut renderer);

    let cursor = mouse::Cursor::Available(Point::new(40.0, 40.0));
    let mut scroll_messages = Vec::new();
    let _ = ui.update(
        &[IcedEvent::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Lines { x: 0.0, y: -3.0 },
        })],
        cursor,
        &mut renderer,
        &mut clipboard::Null,
        &mut scroll_messages,
    );
    assert!(
        !scroll_messages.iter().any(|msg| matches!(msg, Message::View(__inner) if matches!(__inner.as_ref(), ViewMessage::OpenApps))),
        "expanded switcher backdrop must block wheel scrolling behind it"
    );

    let mut click_messages = Vec::new();
    let _ = ui.update(
        &[
            IcedEvent::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            IcedEvent::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ],
        cursor,
        &mut renderer,
        &mut clipboard::Null,
        &mut click_messages,
    );
    assert!(
        click_messages.iter().any(|msg| matches!(
            msg,
            Message::WorkbenchProjects(__inner)
         if matches!(__inner.as_ref(), Event::SwitcherExpanded(Screen::Home, false)))),
        "clicking backdrop should dismiss expanded switcher"
    );
    assert!(
        !click_messages.iter().any(|msg| matches!(msg, Message::View(__inner) if matches!(__inner.as_ref(), ViewMessage::OpenProjects))),
        "expanded switcher backdrop must block clicks to background"
    );
}

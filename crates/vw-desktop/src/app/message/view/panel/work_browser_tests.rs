use std::io;
use std::sync::{Arc, Mutex};

use crate::app::state::{WorkResourceMode, WorkspaceMode};
use crate::app::webview_runtime::{BrowserProcess, WebviewBounds, WorkBrowserEvent};
use crate::app::{App, Message, Screen};

#[test]
fn work_browser_reserves_status_bar_at_bottom() {
    assert_eq!(super::BROWSER_BOTTOM_INSET, crate::app::impls::STATUS_BAR_HEIGHT + 10.0);
}

#[derive(Default)]
struct NavigationProcess {
    #[cfg(target_os = "macos")]
    pid: Option<u32>,
    events: Arc<Mutex<Vec<WorkBrowserEvent>>>,
    commands: Arc<Mutex<Vec<String>>>,
}

impl BrowserProcess for NavigationProcess {
    #[cfg(target_os = "macos")]
    fn pid(&self) -> Option<u32> {
        self.pid
    }

    fn write_protocol(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.commands.lock().unwrap().push(String::from_utf8_lossy(bytes).into_owned());
        Ok(())
    }

    fn take_events(&mut self) -> Vec<WorkBrowserEvent> {
        std::mem::take(&mut self.events.lock().expect("navigation events lock"))
    }

    fn is_running(&mut self) -> io::Result<bool> {
        Ok(true)
    }

    fn terminate(&mut self) -> io::Result<()> {
        Ok(())
    }

    fn terminate_now(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn visible_work_browser_app() -> App {
    let mut app = App::new().0;
    app.navigation_tabs.screen = Screen::Project;
    app.mobile_layout.select(crate::app::state::LayoutPreference::Desktop);
    app.navigation_mode.workspace_mode = WorkspaceMode::Work;
    app.navigation_workspace.work_resource_mode = WorkResourceMode::Browser;
    app.window_size = (1_400.0, 900.0);
    app
}

#[test]
fn split_project_browser_waits_for_its_own_bounds_and_hides_with_its_tab() {
    use crate::app::resource_tabs::{self, Event};
    use iced::widget::pane_grid::Direction;

    let mut app = visible_work_browser_app();
    let _ = app.navigation_tabs.begin_project("/workspace");
    app.navigation_workspace.work_resources_visible = true;
    let project = app.navigation_tabs.active_tab_id.clone().unwrap();
    let _ = resource_tabs::update(&mut app, Event::SplitMain(project.clone(), Direction::Right));
    assert!(super::is_selected(&app));
    assert!(!super::placement(&app).work_mode);
    app.work_browser.closed = false;
    app.work_browser.address = "https://example.com/".into();
    app.work_browser_controller
        .ensure_started_with(
            &app.work_browser.address,
            WebviewBounds { x: 1, y: 2, width: 300, height: 400 },
            |_| Ok(Box::new(NavigationProcess::default())),
        )
        .unwrap();
    let _ = super::sync_lifecycle(&mut app);
    assert!(!app.work_browser_controller.is_visible());
    let bounds = iced::Rectangle { x: 100.0, y: 150.0, width: 390.0, height: 380.0 };
    let _ = super::update(&mut app, super::ViewMessage::WorkBrowserViewportChanged(bounds));
    assert!(app.work_browser_controller.is_visible());
    assert_eq!(app.work_browser.code_viewport, Some(bounds));
    let _ = resource_tabs::update(&mut app, Event::NewSubtab(project));
    let _ = super::sync_lifecycle(&mut app);
    assert!(!app.work_browser_controller.is_visible());
    assert!(app.work_browser.code_viewport.is_none());
}

#[test]
fn split_browsers_share_foreground_visibility_but_keep_separate_viewports() {
    use crate::app::resource_tabs::{self, Event, active_promoted};
    use iced::widget::pane_grid::Direction;

    let mut app = visible_work_browser_app();
    app.navigation_workspace.work_resources_visible = false;
    let _ = resource_tabs::update(&mut app, Event::NewMain);
    let mut panes = Vec::new();
    for (index, address) in ["https://example.com/", "https://example.org/"].into_iter().enumerate()
    {
        if index == 1 {
            let first = app.navigation_tabs.active_tab_id.clone().unwrap();
            let _ = resource_tabs::update(&mut app, Event::SplitMain(first, Direction::Right));
        }
        let id = active_promoted(&app).unwrap();
        let _ = resource_tabs::update(&mut app, Event::AddressChanged(id, address.into()));
        let _ = resource_tabs::update(&mut app, Event::OpenAddress(id));
        let process = NavigationProcess {
            #[cfg(target_os = "macos")]
            pid: Some(21 + index as u32),
            ..Default::default()
        };
        let events = process.events.clone();
        let commands = process.commands.clone();
        let browser = resource_tabs::dynamic_browser_mut(&mut app, id).unwrap();
        browser
            .controller
            .ensure_started_with(
                address,
                WebviewBounds { x: 0, y: 0, width: 10, height: 10 },
                |_| Ok(Box::new(process)),
            )
            .unwrap();
        let bounds =
            iced::Rectangle { x: 700.0 * index as f32, y: 130.0, width: 690.0, height: 350.0 };
        let _ = super::update_dynamic(
            &mut app,
            id,
            super::domain::Message::WorkBrowserViewportChanged(bounds),
        );
        panes.push((id, bounds, events, commands));
    }
    // An unfocused pane may report a resize but cannot edit the active address.
    let _ = super::update_dynamic(
        &mut app,
        panes[0].0,
        super::domain::Message::WorkBrowserAddressChanged("stale".into()),
    );
    panes[0].1.width = 560.0;
    let _ = super::update_dynamic(
        &mut app,
        panes[0].0,
        super::domain::Message::WorkBrowserViewportChanged(panes[0].1),
    );
    assert_eq!(
        resource_tabs::dynamic_browser(&app, panes[0].0).unwrap().state.address,
        "https://example.com/"
    );
    assert_eq!(
        resource_tabs::dynamic_browser(&app, panes[1].0).unwrap().state.address,
        "https://example.org/"
    );
    app.work_browser.window_focused = false;
    for focused in [0, 1] {
        for (index, (_, _, events, _)) in panes.iter().enumerate() {
            events.lock().unwrap().push(WorkBrowserEvent::Focused(index == focused));
        }
        super::poll_runtimes(&mut app);
        let _ = super::sync_lifecycle(&mut app);
        for (id, bounds, _, _) in &panes {
            let browser = resource_tabs::dynamic_browser(&app, *id).unwrap();
            assert!(browser.controller.is_visible());
            assert!(super::dynamic_placement(&app, *id).browser_group_focused);
            assert_eq!(browser.state.code_viewport, Some(*bounds));
        }
    }
    #[cfg(target_os = "macos")]
    for (_, _, _, commands) in &panes {
        let commands = commands.lock().unwrap();
        assert_eq!(commands.iter().filter(|s| s.as_str() == "browser-group 21 22\n").count(), 1);
    }
    app.work_browser.window_focused = true;
    let selected = app.navigation_tabs.active_tab_id.clone().unwrap();
    let _ = resource_tabs::update(&mut app, Event::NewSubtab(selected));
    let _ = super::sync_lifecycle(&mut app);
    assert!(resource_tabs::dynamic_browser(&app, panes[0].0).unwrap().controller.is_visible());
    assert!(!resource_tabs::dynamic_browser(&app, panes[1].0).unwrap().controller.is_visible());
    #[cfg(target_os = "macos")]
    assert!(panes[0].3.lock().unwrap().iter().any(|s| s == "browser-group\n"));
    app.navigation_panels.show_system_settings = true;
    let _ = super::sync_lifecycle(&mut app);
    assert!(!super::any_visible(&app));
}

#[test]
fn hidden_browser_drains_events_more_slowly_and_stops_when_closed() {
    let mut app = visible_work_browser_app();
    app.work_browser.closed = false;
    assert_eq!(super::runtime_tick_interval(&app), Some(std::time::Duration::from_millis(500)));
    app.work_browser.closed = true;
    assert_eq!(super::runtime_tick_interval(&app), None);
}

#[test]
fn terminal_fullscreen_keeps_native_browser_above_dock_and_hides_it_when_expanded() {
    use crate::app::message::TerminalMessage;

    let mut app = visible_work_browser_app();
    app.navigation_workspace.work_resources_visible = true;
    app.work_browser.closed = false;
    app.work_browser.address = "https://example.com/".into();
    app.terminal.set_visible(false);
    app.terminal.height = 220.0;
    let process = NavigationProcess::default();
    let commands = Arc::clone(&process.commands);
    app.work_browser_controller
        .ensure_started_with(
            &app.work_browser.address,
            WebviewBounds { x: 0, y: 0, width: 800, height: 600 },
            |_| Ok(Box::new(process)),
        )
        .expect("controlled browser");

    let take_commands = || std::mem::take(&mut *commands.lock().unwrap());
    let resize_height = |commands: &[String]| {
        commands
            .iter()
            .find_map(|command| {
                let command = command.strip_prefix("resize ")?;
                command.split_whitespace().nth(1)?.parse::<u32>().ok()
            })
            .expect("browser should resize")
    };

    super::sync_lifecycle_result(&mut app).unwrap();
    assert_eq!(super::runtime_tick_interval(&app), Some(std::time::Duration::from_millis(100)));
    let hidden_terminal_height = resize_height(&take_commands());
    app.terminal.set_visible(true);
    super::sync_lifecycle_result(&mut app).unwrap();
    assert_eq!(resize_height(&take_commands()), hidden_terminal_height - 220);

    let _ = app.update(Message::Terminal(Box::new(TerminalMessage::ToggleFullscreen)));
    assert_eq!(take_commands(), ["hide\n"]);
    let _ = app.update(Message::Terminal(Box::new(TerminalMessage::ToggleFullscreen)));
    assert_eq!(take_commands(), ["show\n"]);
    assert_eq!(app.work_browser.address, "https://example.com/");

    app.window_size.1 = 300.0;
    assert!(super::sync_lifecycle_result(&mut app).is_err());
    assert_eq!(take_commands(), ["hide\n"]);
}

#[test]
fn code_browser_follows_the_measured_viewport_and_hides_when_switching_tabs() {
    let mut app = visible_work_browser_app();
    app.navigation_mode.workspace_mode = WorkspaceMode::Code;
    app.navigation_workspace.code_resource_mode = WorkResourceMode::Browser;
    app.navigation_panels.show_diff = true;
    app.work_browser.closed = false;
    app.work_browser.address = "https://example.com/".into();
    let process = NavigationProcess::default();
    let commands = Arc::clone(&process.commands);
    app.work_browser_controller
        .ensure_started_with(
            &app.work_browser.address,
            WebviewBounds { x: 0, y: 0, width: 800, height: 600 },
            |_| Ok(Box::new(process)),
        )
        .expect("controlled browser");

    let _ = super::update(
        &mut app,
        super::ViewMessage::WorkBrowserViewportChanged(iced::Rectangle {
            x: 501.0,
            y: 151.0,
            width: 490.0,
            height: 310.0,
        }),
    );
    assert!(commands.lock().unwrap().iter().any(|command| command == "resize 490 310\n"));

    let _ = app.update(Message::View(Box::new(super::ViewMessage::WorkResourceModeSelected(
        WorkResourceMode::Overview,
    ))));
    assert_eq!(commands.lock().unwrap().last().map(String::as_str), Some("hide\n"));
    assert_eq!(app.work_browser.code_viewport, None);
}

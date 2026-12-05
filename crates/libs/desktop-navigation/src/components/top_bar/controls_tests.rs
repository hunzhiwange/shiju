//! 验证顶部栏窗口控件在不同平台与窗口状态下的行为。
//!
//! 平台与窗口状态分开构造，确保最小化、最大化和关闭动作保持稳定映射。

use super::Message;
use super::controls;
use super::controls::State;
use super::types::WorkspaceMode;
use crate::ui_types::Screen;
use iced::{Element, Length, Size};

#[cfg(not(target_arch = "wasm32"))]
const PROJECT_CONTROL_COUNT: usize = 6;
#[cfg(target_arch = "wasm32")]
const PROJECT_CONTROL_COUNT: usize = 4;
fn test_app() -> State {
    State {
        screen: Screen::Home,
        workspace_mode: WorkspaceMode::default(),
        desktop_locale: config_ui::DesktopLocale::SimplifiedChinese,
        show_settings: false,
        show_diff: false,
        show_file_manager: false,
        work_sidebar_collapsed: false,
        terminal_visible: false,
        pet_visible: false,
    }
}

fn assert_project_toolbar_shape(element: &Element<'_, Message>) {
    assert_eq!(element.as_widget().size(), Size::new(Length::Shrink, Length::Shrink));

    let controls = element.as_widget().children();
    assert_eq!(controls.len(), PROJECT_CONTROL_COUNT);
    assert!(controls.iter().all(|control| control.children.len() == 2));
}

#[test]
fn settings_button_builds_compact_tooltip_control() {
    let element =
        controls::settings_button(desktop_i18n::I18n::new(config_ui::DesktopLocale::English));

    assert_eq!(element.as_widget().size(), Size::new(Length::Shrink, Length::Fixed(24.0)));
    assert_eq!(element.as_widget().children().len(), 2);
}

#[test]
fn project_view_tools_returns_empty_space_for_every_non_project_screen() {
    let mut app = test_app();
    let non_project_screens = [
        Screen::Home,
        Screen::Preview,
        Screen::Apps,
        Screen::Usage,
        Screen::Knowledge,
        Screen::WorkflowTool,
        Screen::WorkflowManager,
        Screen::TaskBoard,
    ];

    for screen in non_project_screens {
        app.screen = screen;
        let element = controls::project_view_tools(&app);

        assert_eq!(element.as_widget().size(), Size::new(Length::Shrink, Length::Shrink));
        assert!(element.as_widget().children().is_empty());
    }
}

#[test]
fn project_view_tools_builds_project_controls_when_panels_are_hidden() {
    let mut app = test_app();
    app.screen = Screen::Project;
    app.workspace_mode = WorkspaceMode::Code;
    app.show_settings = false;
    app.terminal_visible = false;
    app.show_diff = false;
    app.show_file_manager = false;

    let element = controls::project_view_tools(&app);

    assert_project_toolbar_shape(&element);
}

#[test]
fn project_view_tools_builds_project_controls_when_panels_are_visible() {
    let mut app = test_app();
    app.screen = Screen::Project;
    app.workspace_mode = WorkspaceMode::Code;
    app.show_settings = true;
    app.terminal_visible = true;
    app.show_diff = true;
    app.show_file_manager = true;
    #[cfg(not(target_arch = "wasm32"))]
    {
        app.pet_visible = true;
    }

    let element = controls::project_view_tools(&app);

    assert_project_toolbar_shape(&element);
}

#[test]
fn work_project_tools_share_the_code_toolbar_shape() {
    let mut app = test_app();
    app.screen = Screen::Project;
    app.workspace_mode = WorkspaceMode::Work;
    app.terminal_visible = true;
    app.show_diff = true;

    let element = controls::project_view_tools(&app);

    assert_project_toolbar_shape(&element);
}

#[tokio::test(flavor = "multi_thread")]
async fn toolbar_clicks_emit_review_tree_and_terminal_toggles_in_both_modes() {
    use iced::advanced::{Layout, Shell, clipboard, layout, mouse, widget::Tree};
    use iced::{Event, Font, Pixels, Point, Rectangle};
    let renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .expect("headless renderer");
    let mut app = test_app();
    app.screen = Screen::Project;
    for mode in [WorkspaceMode::Code, WorkspaceMode::Work] {
        app.workspace_mode = mode;
        app.show_file_manager = mode == WorkspaceMode::Work;
        let mut element = controls::project_view_tools(&app);
        let mut tree = Tree::new(element.as_widget());
        let node = element.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, Size::new(600.0, 40.0)),
        );
        let (mut review_toggles, mut file_tree_toggles, mut terminal_toggles) = (0, 0, 0);
        for child in Layout::new(&node).children() {
            let point = child.bounds().center();
            let mut messages = Vec::new();
            for event in [
                mouse::Event::ButtonPressed(mouse::Button::Left),
                mouse::Event::ButtonReleased(mouse::Button::Left),
            ] {
                let mut shell = Shell::new(&mut messages);
                element.as_widget_mut().update(
                    &mut tree,
                    &Event::Mouse(event),
                    Layout::new(&node),
                    mouse::Cursor::Available(Point::new(point.x, point.y)),
                    &renderer,
                    &mut clipboard::Null,
                    &mut shell,
                    &Rectangle::with_size(Size::new(600.0, 40.0)),
                );
            }
            for message in messages {
                match message {
                    Message::ToggleDiffPanel => review_toggles += 1,
                    Message::FileManagerPanelVisible(visible) => {
                        assert_eq!(visible, !app.show_file_manager);
                        file_tree_toggles += 1;
                    }
                    Message::ToggleTerminalPanel => terminal_toggles += 1,
                    _ => {}
                }
            }
        }
        assert_eq!(review_toggles, 1, "{mode:?} review toggle");
        assert_eq!(file_tree_toggles, 1, "{mode:?} file tree toggle");
        assert_eq!(
            terminal_toggles,
            usize::from(!cfg!(target_arch = "wasm32")),
            "{mode:?} terminal visibility must follow platform support"
        );
    }
}

use iced::advanced::renderer::Headless;

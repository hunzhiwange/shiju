use super::*;
use crate::app::{Screen, message::ViewMessage, state::window_state::MainWindowState};
use desktop_navigation::components::top_bar::types::AppTab;
use iced::advanced::{clipboard, renderer::Headless};
use iced::{Font, Pixels};
use iced_runtime::UserInterface;

#[derive(Default)]
struct Labels(Vec<String>);

impl widget::Operation for Labels {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn widget::Operation)) {
        visit(self);
    }

    fn text(&mut self, _: Option<&widget::Id>, _: Rectangle, text: &str) {
        self.0.push(text.to_owned());
    }
}

fn render(
    ui: &mut UserInterface<'_, Message, Theme, Renderer>,
    renderer: &mut Renderer,
    theme: &Theme,
) -> Vec<String> {
    let cursor = mouse::Cursor::Unavailable;
    let _ = ui.update(
        &[Event::Window(window::Event::RedrawRequested(iced::time::Instant::now()))],
        cursor,
        renderer,
        &mut clipboard::Null,
        &mut Vec::new(),
    );
    ui.draw(renderer, theme, &renderer::Style { text_color: theme.palette().text }, cursor);
    let mut labels = Labels::default();
    ui.operate(renderer, &mut labels);
    labels.0
}

#[tokio::test]
async fn background_windows_render_their_own_tabs_and_git_content_across_focus_changes() {
    let mut renderer = <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
        .await
        .expect("headless renderer");
    let mut app = App::new().0;
    app.startup_state = crate::app::state::NativeStartupState::Ready;
    app.general_settings.desktop_locale = config_ui::DesktopLocale::SimplifiedChinese;
    let home = window::Id::unique();
    let git = window::Id::unique();
    app.register_window_ids(home, None);
    app.navigation_tabs.screen = Screen::Home;
    app.navigation_tabs.open_tabs.push(AppTab {
        id: "usage".into(),
        title: "A".into(),
        screen: Screen::Usage,
        project_path: None,
    });
    app.main_tabs.aliases.insert("usage".into(), "窗口甲".into());

    let mut second = MainWindowState::for_new_window(&app);
    second.navigation_tabs.screen = Screen::GitWorkbench;
    second.navigation_tabs.open_tabs.push(AppTab {
        id: "git_workbench".into(),
        title: "Git".into(),
        screen: Screen::GitWorkbench,
        project_path: None,
    });
    second.navigation_tabs.active_tab_id = Some("git_workbench".into());
    second.main_tabs.aliases.insert("git_workbench".into(), "窗口乙".into());
    app.insert_secondary_window(git, second);
    let mut host = WindowHost::new(app);
    for (focused, theme) in [(home, Theme::Dark), (git, Theme::Light)] {
        let _ = host.update(Message::View(ViewMessage::WindowFocused(focused)));
        let size = Size::new(1200.0, 800.0);
        let mut a =
            UserInterface::build(host.view_window(home), size, Default::default(), &mut renderer);
        let mut b =
            UserInterface::build(host.view_window(git), size, Default::default(), &mut renderer);
        for _ in 0..2 {
            let labels_a = render(&mut a, &mut renderer, &theme);
            let labels_b = render(&mut b, &mut renderer, &theme);
            assert!(labels_a.iter().any(|s| s == "窗口甲"));
            assert!(!labels_a.iter().any(|s| s == "窗口乙"));
            assert!(labels_b.iter().any(|s| s == "窗口乙"));
            assert!(labels_b.iter().any(|s| s == "请选择项目"));
            assert!(!labels_b.iter().any(|s| s == "窗口甲"));
        }
        host.active(|app| {
            assert_eq!(app.main_windows.active_id(), Some(focused));
            assert_eq!(app.main_window_id, Some(focused));
            assert!(!app.main_windows.is_background_update());
        });
    }

    let _ = host.update(Message::View(ViewMessage::WindowClosed(git)));
    host.active(|app| assert_eq!(app.main_windows.active_id(), Some(home)));
    let mut remaining = UserInterface::build(
        host.view_window(home),
        Size::new(1200.0, 800.0),
        Default::default(),
        &mut renderer,
    );
    let labels = render(&mut remaining, &mut renderer, &Theme::Light);
    assert!(labels.iter().any(|s| s == "窗口甲"));
    assert!(!labels.iter().any(|s| s == "窗口乙"));
}

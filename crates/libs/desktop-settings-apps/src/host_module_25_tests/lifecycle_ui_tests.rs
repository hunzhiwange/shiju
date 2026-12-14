use super::page_fixture::{self as system_settings_apps, *};
use super::page_fixture::lifecycle;
use desktop_i18n::I18n;
use iced::advanced::renderer::{Headless, Style};
use iced::advanced::widget::operation::{Operation, Scrollable};
use iced::advanced::{Layout, Shell, clipboard, layout, widget::Tree};
use iced::{Element, Event, Font, Length, Point, Rectangle, Renderer, Size, Theme, Vector, mouse};
use iced_runtime::user_interface::{Cache, UserInterface};
use vw_api_app_identity::{
    AppId, AppInstallationEnvironment, AppInstallationId,
    AppInstallationSource,
};
use vw_api_app_operations::{
    AppActionPreview, AppActionPreviewId, AppActionPreviewRequest, AppActionTarget,
    AppLifecycleAction,
};

fn default_i18n() -> I18n {
    I18n::new(config_ui::DesktopLocale::SimplifiedChinese)
}

fn base() -> Element<'static, Message> {
    iced::widget::button(iced::widget::text("Underlying application catalog"))
        .width(Length::Fill)
        .height(Length::Fill)
        .on_press(system_settings_apps::message(AppsCatalogMessage::Refresh))
        .into()
}

async fn renderer() -> Renderer {
    static FONTS: std::sync::Once = std::sync::Once::new();
    FONTS.call_once(|| {
        let mut fonts = iced::advanced::graphics::text::font_system().write().unwrap();
        for font in desktop_assets::fonts::load_all() {
            fonts.load_font(font);
        }
    });
    Renderer::new(Font::with_name("Noto Sans CJK SC"), 14.0.into(), Some("tiny-skia"))
        .await
        .unwrap()
}

fn at<'a>(node: &'a layout::Node, path: &[usize]) -> Layout<'a> {
    path.iter().fold(Layout::new(node), |node, &index| {
        node.children().nth(index).unwrap_or_else(|| panic!("missing layout path {path:?}"))
    })
}

fn capture(element: Element<'_, Message>, renderer: &mut Renderer, size: Size<u32>, name: &str) {
    let mut ui = UserInterface::build(
        element,
        Size::new(size.width as f32, size.height as f32),
        Cache::new(),
        renderer,
    );
    for (theme, suffix) in [(Theme::Light, "light"), (Theme::Dark, "dark")] {
        let cursor = mouse::Cursor::Unavailable;
        ui.update(
            &[Event::Window(iced::window::Event::RedrawRequested(iced::time::Instant::now()))],
            cursor,
            renderer,
            &mut clipboard::Null,
            &mut Vec::new(),
        );
        ui.draw(renderer, &theme, &Style { text_color: theme.palette().text }, cursor);
        save(renderer, &theme, size, &format!("{name}-{suffix}"));
    }
}

fn save(renderer: &mut Renderer, theme: &Theme, size: Size<u32>, name: &str) {
    let pixels = renderer.screenshot(size, 1.0, theme.palette().background);
    if let Some(directory) = std::env::var_os("SHIJU_SETTINGS_PREVIEW_DIR") {
        image::save_buffer(
            std::path::PathBuf::from(directory).join(format!("{name}.png")),
            &pixels,
            size.width,
            size.height,
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
}

fn lifecycle_fixture(action: AppLifecycleAction) -> AppsCatalogState {
    let mut state =
        AppsCatalogState { host: "fixture-虚构-測試-host".into(), ..Default::default() };
    let request = AppActionPreviewRequest {
        app_id: AppId::Hermes,
        action,
        target: if action == AppLifecycleAction::Install {
            AppActionTarget::Environment { environment: AppInstallationEnvironment::Linux }
        } else {
            AppActionTarget::Installation {
                installation_id: AppInstallationId("fixture-instance".into()),
            }
        },
    };
    state.lifecycle.request = Some(request.clone());
    state.lifecycle.target_label =
        format!("目标路径：/隔离/測試/{}\n来源：fixture", "long-path/".repeat(16));
    state.lifecycle.preview = Some(AppActionPreview {
        preview_id: AppActionPreviewId("preview-fixture".into()),
        request,
        source: AppInstallationSource::System,
        confirmation_required: true,
        summary: "虚构预检摘要\nVerify the target and source.\n請核對目標。".repeat(6),
        display_command: None,
    });
    state
}

#[tokio::test]
async fn ui_refresh_07_renders_modal_states() {
    let i18n = desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese);
    let mut renderer = renderer().await;
    for action in
        [AppLifecycleAction::Install, AppLifecycleAction::Update, AppLifecycleAction::Uninstall]
    {
        let state = lifecycle_fixture(action);
        capture(
            lifecycle::overlay(i18n, &state.lifecycle, &state.host, base()),
            &mut renderer,
            Size::new(420, 280),
            &format!("{action:?}"),
        );
    }
}

const CARD: &[usize] = &[1, 1, 0, 0];

struct Scene<'a> {
    ui: UserInterface<'a, Message, Theme, Renderer>,
    node: layout::Node,
    size: Size,
}

impl<'a> Scene<'a> {
    fn new(mut element: Element<'a, Message>, renderer: &mut Renderer, size: Size) -> Self {
        let mut tree = Tree::new(element.as_widget());
        let node = element.as_widget_mut().layout(
            &mut tree,
            renderer,
            &layout::Limits::new(Size::ZERO, size),
        );
        Self { ui: UserInterface::build(element, size, Cache::new(), renderer), node, size }
    }

    fn bounds(&self, path: &[usize]) -> Rectangle {
        at(&self.node, &[CARD, path].concat()).bounds()
    }

    fn send(
        &mut self,
        renderer: &mut Renderer,
        events: &[Event],
        point: Point,
    ) -> Vec<AppsCatalogMessage> {
        let mut messages = Vec::new();
        self.ui.update(
            events,
            mouse::Cursor::Available(point),
            renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        messages
            .into_iter()
            .map(|message| match message {
                Message::Settings(SettingsMessage::AppsCatalog(message)) => message,
                other => panic!("unexpected message {other:?}"),
            })
            .collect()
    }

    fn click(&mut self, renderer: &mut Renderer, path: &[usize]) -> Vec<AppsCatalogMessage> {
        self.send(
            renderer,
            &[
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            ],
            self.bounds(path).center(),
        )
    }

    fn hover(&mut self, renderer: &mut Renderer, point: Point) {
        assert!(
            self.send(
                renderer,
                &[Event::Mouse(mouse::Event::CursorMoved { position: point })],
                point
            )
            .is_empty()
        );
    }

    fn draw(&mut self, renderer: &mut Renderer, theme: &Theme, point: Point, name: &str) {
        assert!(
            self.send(
                renderer,
                &[Event::Window(iced::window::Event::RedrawRequested(iced::time::Instant::now()))],
                point
            )
            .is_empty()
        );
        self.ui.draw(
            renderer,
            theme,
            &Style { text_color: theme.palette().text },
            mouse::Cursor::Available(point),
        );
        save(renderer, theme, Size::new(self.size.width as u32, self.size.height as u32), name);
    }
}

#[derive(Default)]
struct BodyOffset(f32);

impl Operation for BodyOffset {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        _id: Option<&iced::advanced::widget::Id>,
        bounds: Rectangle,
        content: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        assert!(bounds.height < content.height, "short window must overflow only the body");
        self.0 = translation.y;
    }
}

#[tokio::test]
async fn ui_refresh_07_layout_and_interaction() {
    let i18n = desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese);
    use super::page_fixture::lifecycle;
    let mut renderer = renderer().await;
    let size = Size::new(420.0, 280.0);
    for action in
        [AppLifecycleAction::Install, AppLifecycleAction::Update, AppLifecycleAction::Uninstall]
    {
        let state = lifecycle_fixture(action);
        let mut scene = Scene::new(
            lifecycle::overlay(i18n, &state.lifecycle, &state.host, base()),
            &mut renderer,
            size,
        );
        let card = scene.bounds(&[]);
        assert_eq!(card.width, size.width - 2.0 * (12.0 + 12.0));
        assert!((card.center_x() - size.width / 2.0).abs() < 0.5);
        assert!((card.center_y() - size.height / 2.0).abs() < 0.5);
        let header = scene.bounds(&[0, 0]);
        let close = scene.bounds(&[0, 0, 1]);
        assert!((header.center_y() - close.center_y()).abs() < 0.5);
        let scroll = scene.bounds(&[0, 1]);
        let footer = scene.bounds(&[0, 2]);
        let content = scene.bounds(&[0, 1, 0, 0]);
        assert!(header.y + header.height < scroll.y);
        assert!(scroll.y + scroll.height < footer.y);
        assert!(footer.y + footer.height < card.y + card.height);
        assert!((content.x - scroll.x - 7.0).abs() < 0.5);
        assert!(scroll.x + scroll.width - content.x - content.width >= 7.0);
        let mut offset = BodyOffset::default();
        scene.ui.operate(&renderer, &mut offset);
        assert_eq!(offset.0, 0.0);
        let scroll_point = scroll.center();
        let wheel = Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Pixels { x: 0.0, y: -160.0 },
        });
        assert!(scene.send(&mut renderer, &[wheel], scroll_point).is_empty());
        scene.ui.operate(&renderer, &mut offset);
        assert!(offset.0 > 0.0, "wheel must scroll the preview body");
        scene.hover(&mut renderer, scene.bounds(&[0, 2, 2]).center());
        scene.draw(&mut renderer, &Theme::Dark, scroll_point, &format!("{action:?}-scrolled-dark"));
        assert!(matches!(
            scene.click(&mut renderer, &[0, 2, 1]).as_slice(),
            [AppsCatalogMessage::Lifecycle(LifecycleMessage::Close)]
        ));
        assert!(matches!(
            scene.click(&mut renderer, &[0, 2, 2]).as_slice(),
            [AppsCatalogMessage::Lifecycle(LifecycleMessage::Confirm)]
        ));
    }
}

#[tokio::test]
async fn ui_refresh_07_preserves_lifecycle_disabled_states() {
    let mut renderer = renderer().await;
    let size = Size::new(640.0, 640.0);
    let mut state = lifecycle_fixture(AppLifecycleAction::Uninstall);
    state.lifecycle.busy = true;
    let mut scene = Scene::new(
        view_overlays(&state, default_i18n(), &Theme::Light, base()),
        &mut renderer,
        size,
    );
    assert!(scene.click(&mut renderer, &[0, 2, 2]).is_empty());
    drop(scene);
    state.lifecycle.busy = false;
    state.lifecycle.preview.as_mut().unwrap().source = AppInstallationSource::Unknown;
    let mut scene = Scene::new(
        view_overlays(&state, default_i18n(), &Theme::Light, base()),
        &mut renderer,
        size,
    );
    assert!(scene.click(&mut renderer, &[0, 2, 2]).is_empty());
}

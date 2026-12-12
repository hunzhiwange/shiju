#![cfg(not(target_arch = "wasm32"))]

use super::fixture::*;
use config_ui::{DesktopLocale, GatewayClientSystemSettingsConfig};
use iced::advanced::{
    clipboard,
    renderer::{Headless, Style},
};
use iced::{Event, Font, Renderer, Size, Theme, mouse};
use iced_runtime::user_interface::{Cache, UserInterface};
fn isolated(test: &str) -> bool {
    const CHILD: &str = "SHIJU_UI_REFRESH_21_CHILD";
    if std::env::var_os(CHILD).is_some() {
        return true;
    }
    let home = tempfile::tempdir().unwrap();
    let config = GatewayClientSystemSettingsConfig {
        host: "[".into(),
        servers: Vec::new(),
        ..Default::default()
    };
    std::fs::write(
        home.path().join("gateway-client-bootstrap.json"),
        serde_json::to_vec(&config).unwrap(),
    )
    .unwrap();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &format!("{}::{test}", module_path!().split_once("::").unwrap().1)])
        .env(CHILD, "1")
        .env("HOME", home.path())
        .env("VIBEWINDOW_CONFIG_DIR", home.path())
        .env("VIBEWINDOW_WORKSPACE", home.path())
        .current_dir(home.path())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed; 0 failed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    false
}

async fn renderer() -> Renderer {
    {
        let mut fonts = iced::advanced::graphics::text::font_system().write().unwrap();
        for font in desktop_assets::fonts::load_all() {
            fonts.load_font(font);
        }
    }
    Renderer::new(Font::with_name("Noto Sans CJK SC"), 14.0.into(), Some("tiny-skia"))
        .await
        .unwrap()
}

type Ui<'a> = UserInterface<'a, Message, Theme, Renderer>;

fn scene<'a>(view: Element<'a, Message>, renderer: &mut Renderer, size: Size<u32>) -> Ui<'a> {
    UserInterface::build(
        view,
        Size::new(size.width as f32, size.height as f32),
        Cache::new(),
        renderer,
    )
}

fn send(
    ui: &mut Ui<'_>,
    renderer: &mut Renderer,
    cursor: mouse::Cursor,
    events: &[Event],
) -> Vec<Message> {
    let mut messages = Vec::new();
    ui.update(events, cursor, renderer, &mut clipboard::Null, &mut messages);
    messages.retain(|message| !matches!(message, Message::None));
    messages
}

fn capture(
    ui: &mut Ui<'_>,
    renderer: &mut Renderer,
    theme: &Theme,
    size: Size<u32>,
    name: &str,
    cursor: mouse::Cursor,
) -> Vec<u8> {
    assert!(
        send(
            ui,
            renderer,
            cursor,
            &[Event::Window(iced::window::Event::RedrawRequested(iced::time::Instant::now()))],
        )
        .is_empty()
    );
    ui.draw(renderer, theme, &Style { text_color: theme.palette().text }, cursor);
    let pixels = renderer.screenshot(size, 1.0, theme.palette().background);
    if let Some(directory) = std::env::var_os("SHIJU_UI_REFRESH_21_SCREENSHOTS") {
        image::save_buffer(
            std::path::PathBuf::from(directory).join(format!("{name}.png")),
            &pixels,
            size.width,
            size.height,
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
    pixels
}

fn fixture() -> Fixture {
    let mut app = Fixture::default();
    app.reliability_settings.provider_retries = 3;
    app.reliability_settings.provider_backoff_ms = 60_000;
    app.reliability_settings.channel_initial_backoff_secs = 12;
    app.reliability_settings.channel_max_backoff_secs = 60;
    app.reliability_settings.scheduler_poll_secs = 3600;
    app.reliability_settings.scheduler_retries = 0;
    app
}

#[derive(Default)]
struct Geometry {
    labels: Vec<(String, iced::Rectangle)>,
}

impl iced::advanced::widget::Operation for Geometry {
    fn traverse(&mut self, children: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation)) {
        children(self);
    }

    fn text(
        &mut self,
        _: Option<&iced::advanced::widget::Id>,
        bounds: iced::Rectangle,
        value: &str,
    ) {
        self.labels.push((value.into(), bounds));
    }

}

impl Geometry {
    fn label(&self, value: &str) -> iced::Rectangle {
        self.labels
            .iter()
            .find(|(label, _)| label == value)
            .unwrap_or_else(|| panic!("missing label {value}: {:?}", self.labels))
            .1
    }

}

fn geometry(ui: &mut Ui<'_>, renderer: &Renderer) -> Geometry {
    let mut geometry = Geometry::default();
    ui.operate(renderer, &mut geometry);
    geometry
}

fn click(ui: &mut Ui<'_>, renderer: &mut Renderer, point: iced::Point) -> Vec<Message> {
    send(
        ui,
        renderer,
        mouse::Cursor::Available(point),
        &[
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ],
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn ui_refresh_21_preserves_values_and_disabled_states() {
    use crate::messages::SettingsMessage;
    use iced::Point;

    if !isolated("ui_refresh_21_preserves_values_and_disabled_states") {
        return;
    }
    let mut app = fixture();
    let mut renderer = renderer().await;
    app.desktop_locale = DesktopLocale::SimplifiedChinese;
    let size = Size::new(640, 1320);
    let mut ui = scene(reliability::view(&app), &mut renderer, size);
    let positions = geometry(&mut ui, &renderer);
    let badge = positions.label("60 s");
    assert!((badge.center_y() - positions.label("频道最大退避").center_y()).abs() < 0.5);
    let point = Point::new(badge.x - 70.0, badge.center_y());
    let press = send(
        &mut ui,
        &mut renderer,
        mouse::Cursor::Available(point),
        &[Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))],
    );
    assert!(matches!(
        press.as_slice(),
        [Message::Settings(SettingsMessage::ReliabilityChannelMaxBackoffSecsChanged(value))] if (12..=3600).contains(value)
    ));
    for (x, expected) in [(10.0, 12), (630.0, 3600)] {
        let point = Point::new(x, badge.center_y());
        assert!(matches!(
            send(&mut ui, &mut renderer, mouse::Cursor::Available(point), &[
                Event::Mouse(mouse::Event::CursorMoved { position: point }),
            ]).as_slice(),
            [Message::Settings(SettingsMessage::ReliabilityChannelMaxBackoffSecsChanged(value))] if *value == expected
        ));
    }
    assert!(
        send(
            &mut ui,
            &mut renderer,
            mouse::Cursor::Unavailable,
            &[Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),]
        )
        .is_empty()
    );
    drop(ui);

    // Help overlays keep the underlying form inactive, including its sliders.
    app.reliability_settings.show_help_modal = true;
    let size = Size::new(420, 560);
    let mut ui =
        scene(reliability::view_overlays(&app, reliability::view(&app)), &mut renderer, size);
    let cursor = mouse::Cursor::Available(Point::new(200.0, 380.0));
    let before = capture(&mut ui, &mut renderer, &Theme::Dark, size, "help-before-scroll", cursor);
    assert!(
        send(
            &mut ui,
            &mut renderer,
            cursor,
            &[Event::Mouse(mouse::Event::WheelScrolled {
                delta: mouse::ScrollDelta::Pixels { x: 0.0, y: -380.0 }
            }),]
        )
        .is_empty()
    );
    let after = capture(&mut ui, &mut renderer, &Theme::Dark, size, "help-after-scroll", cursor);
    let header_bytes = 60 * size.width as usize * 4;
    assert_eq!(&before[..header_bytes], &after[..header_bytes], "help actions must not scroll");
    assert_ne!(&before[header_bytes..], &after[header_bytes..]);
    assert!(click(&mut ui, &mut renderer, Point::new(200.0, 380.0)).is_empty());
    assert!(matches!(
        click(&mut ui, &mut renderer, Point::new(382.0, 36.0)).as_slice(),
        [Message::Settings(SettingsMessage::ReliabilityHelpClose)]
    ));
}

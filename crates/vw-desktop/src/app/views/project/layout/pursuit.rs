use crate::app::components::input_panel::ComposerPane;
use crate::app::{App, Message};
use config_ui::DesktopLocale;
use iced::widget::{Space, column, container, image, row, text};
use iced::{Color, ContentFit, Element, Length, Rectangle, Size};

pub(super) fn banner(
    app: &App,
    pane: ComposerPane<'_>,
    size: Size,
    dark: bool,
) -> Element<'static, Message> {
    // Keep a stable slot above the editor as split panes resize.
    if size.width < 440.0 || size.height < 430.0 {
        return Space::new().height(0).into();
    }
    let (route, timer) = match app.general_settings.desktop_locale {
        DesktopLocale::SimplifiedChinese => {
            (if dark { "雨夜山道" } else { "红杉海岸" }, "处理用时")
        }
        DesktopLocale::TraditionalChinese => {
            (if dark { "雨夜山道" } else { "紅杉海岸" }, "處理時間")
        }
        DesktopLocale::English => (if dark { "NIGHT PASS" } else { "REDWOOD" }, "PROCESSING"),
    };
    let elapsed = pane.runtime.map_or(0, |runtime| {
        runtime.request_lifecycle.processing_timer.elapsed_ms_at(web_time::Instant::now()) / 1000
    });
    let cyan = Color::from_rgb8(99, 222, 255);
    let orange = Color::from_rgb8(255, 137, 58);
    let Some(path) =
        app.appearance.active_theme_skin.as_ref().and_then(|skin| skin.background_path.as_deref())
    else {
        return Space::new().height(0).into();
    };
    let handle = image::Handle::from_path(path.to_owned());
    // Both bundled 1920x1200 scenes have a route inset at the lower left.
    let map = image(handle.clone())
        .crop(Rectangle { x: 8, y: 805, width: 330, height: 330 })
        .width(52)
        .height(52);
    let scene = image(handle)
        .crop(Rectangle { x: 380, y: 432, width: 1200, height: 192 })
        .width(Length::Fill)
        .height(56)
        .content_fit(ContentFit::Cover);
    let clock = column![
        text(timer).size(11).color(cyan),
        text(format!("{:02}:{:02}", elapsed / 60, elapsed % 60))
            .size(17)
            .font(iced::Font::MONOSPACE)
            .color(Color::WHITE)
    ]
    .width(94)
    .spacing(2);
    let strip = row![
        map,
        text(route).size(13).color(orange),
        container(scene).width(Length::Fill).height(56).clip(true),
        clock,
    ]
    .align_y(iced::Center);
    container(strip.spacing(12))
        .padding([0, 12])
        .width(Length::Fill)
        .style(|_| container::Style {
            background: Some(Color::from_rgb8(12, 22, 34).into()),
            ..Default::default()
        })
        .into()
}

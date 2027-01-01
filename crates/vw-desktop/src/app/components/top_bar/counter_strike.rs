use super::{App, ClassicThemeChrome, Message, classic_theme_chrome};
use config_ui::DesktopLocale;
use iced::{
    Color, Element, Length,
    widget::{Space, container, image, row, text},
};
use std::sync::LazyLock;

pub(super) const HEIGHT: f32 = 42.0;

pub(super) fn active(app: &App) -> bool {
    matches!(
        classic_theme_chrome(app),
        Some(ClassicThemeChrome::CounterStrikeLight | ClassicThemeChrome::CounterStrikeDark)
    )
}

pub(super) fn panel(app: &App, chrome: ClassicThemeChrome) -> Element<'static, Message> {
    static PLAYER: LazyLock<image::Handle> =
        LazyLock::new(|| image::Handle::from_bytes(include_bytes!("player.webp").as_slice()));
    static SNIPER: LazyLock<image::Handle> =
        LazyLock::new(|| image::Handle::from_bytes(include_bytes!("sniper.webp").as_slice()));

    // Hold the clock and match score on the winning shot for five seconds.
    let elapsed = chrono::Utc::now().timestamp().rem_euclid(15).min(10);
    let kills = elapsed / 2;
    let (replay, labels) = match app.general_settings.desktop_locale {
        DesktopLocale::SimplifiedChinese => {
            ("决胜局回放", ["狙击手", "首杀", "双杀", "三杀", "四杀", "五连绝世"])
        }
        DesktopLocale::TraditionalChinese => {
            ("決勝局重播", ["狙擊手", "首殺", "雙殺", "三殺", "四殺", "五連絕世"])
        }
        DesktopLocale::English => (
            "FINAL REPLAY",
            ["Sniper", "First kill", "Double kill", "Triple kill", "Quad kill", "ACE"],
        ),
    };
    let (base, ink, accent) = if chrome.is_dark() {
        (Color::from_rgb8(21, 25, 18), Color::WHITE, Color::from_rgb8(255, 189, 60))
    } else {
        (
            Color::from_rgb8(243, 239, 228),
            Color::from_rgb8(30, 40, 24),
            Color::from_rgb8(146, 62, 8),
        )
    };
    let mut marks = row![].spacing(4);
    for index in 0..5 {
        let fill = if index < kills { accent } else { Color { a: 0.2, ..ink } };
        marks = marks.push(container(Space::new().width(12).height(8)).style(move |_| {
            container::Style { background: Some(fill.into()), ..Default::default() }
        }));
    }
    let board = row![
        image(PLAYER.clone()).width(34).height(34),
        text(replay).size(12).color(ink),
        text(if kills == 5 { "16 : 14" } else { "15 : 14" }).size(17).color(accent),
        text(format!("00:{:02}", 12 - elapsed)).size(14).color(ink),
        image(SNIPER.clone()).width(34).height(34),
        text(format!("1 v {}", 5 - kills)).size(14).color(ink),
        marks,
        text(labels[kills as usize]).width(84).size(15).color(accent),
    ]
    .align_y(iced::Center)
    .spacing(10);
    container(board)
        .center_x(Length::Fill)
        .center_y(HEIGHT)
        .clip(true)
        .style(move |_| container::Style { background: Some(base.into()), ..Default::default() })
        .into()
}

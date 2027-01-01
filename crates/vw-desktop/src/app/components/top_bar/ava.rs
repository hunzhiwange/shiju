use super::{App, ClassicThemeChrome, Message, classic_theme_chrome};
use config_ui::DesktopLocale;
use iced::{
    Color, Element, Length,
    widget::{Space, container, row, text},
};

pub(super) const HEIGHT: f32 = 36.0;

pub(super) fn active(app: &App) -> bool {
    matches!(
        classic_theme_chrome(app),
        Some(ClassicThemeChrome::AvaWarfareLight | ClassicThemeChrome::AvaWarfareDark)
    )
}

pub(super) fn panel(app: &App, chrome: ClassicThemeChrome) -> Element<'static, Message> {
    // Three 20-second legs followed by a five-second finish screen.
    let elapsed = chrono::Utc::now().timestamp().rem_euclid(65).min(60);
    let remaining = 60 - elapsed;
    let (title, finish) = match app.general_settings.desktop_locale {
        DesktopLocale::SimplifiedChinese => ("模拟护送", "抵达终点"),
        DesktopLocale::TraditionalChinese => ("模擬護送", "抵達終點"),
        DesktopLocale::English => ("Escort demo", "Delivered"),
    };
    let background = match chrome {
        ClassicThemeChrome::AvaWarfareDark => Color::from_rgb8(12, 24, 19),
        _ => Color::from_rgb8(40, 60, 48),
    };
    let blue = Color::from_rgb8(116, 208, 255);
    let gold = Color::from_rgb8(255, 210, 110);
    let mut route = row![].spacing(6);
    for leg in 0..3 {
        let mut ticks = row![].spacing(1);
        for tick in 0..10 {
            let at = leg * 20 + tick * 2;
            let color = if elapsed >= at + 2 {
                blue
            } else if elapsed >= at {
                gold
            } else {
                Color::from_rgb8(94, 111, 105)
            };
            ticks = ticks.push(container(Space::new().width(5).height(8)).style(move |_| {
                container::Style { background: Some(color.into()), ..Default::default() }
            }));
        }
        route = route.push(ticks);
    }
    let board = row![
        text(title).size(13).color(Color::WHITE),
        text("EU").size(14).color(blue),
        route,
        text("NRF").size(14).color(Color::from_rgb8(255, 139, 119)),
        text(format!("{:02}:{:02}", remaining / 60, remaining % 60)).size(16).color(gold),
        text(if remaining == 0 {
            finish.to_owned()
        } else {
            format!("CP  {}/3", elapsed / 20 + 1)
        })
        .size(13)
        .color(Color::WHITE),
    ]
    .spacing(12)
    .align_y(iced::Center);
    container(board)
        .center_x(Length::Fill)
        .center_y(HEIGHT)
        .clip(true)
        .style(move |_| container::Style {
            background: Some(background.into()),
            ..Default::default()
        })
        .into()
}

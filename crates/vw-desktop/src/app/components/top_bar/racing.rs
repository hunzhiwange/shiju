use super::{App, ClassicThemeChrome, Message, classic_theme_chrome};
use iced::{
    Color, Element, Length,
    widget::{Space, container, row, svg, text},
};

pub(super) const HEIGHT: f32 = 38.0;

pub(super) fn active(app: &App) -> bool {
    matches!(
        classic_theme_chrome(app),
        Some(
            ClassicThemeChrome::QqSpeedLight
                | ClassicThemeChrome::QqSpeedDark
                | ClassicThemeChrome::NeedForSpeedLight
                | ClassicThemeChrome::NeedForSpeedDark
        )
    )
}

fn graphic(source: &'static str, width: u32) -> svg::Svg<'static> {
    svg::Svg::new(svg::Handle::from_memory(source.as_bytes())).width(width).height(28)
}

pub(super) fn panel(chrome: ClassicThemeChrome) -> Element<'static, Message> {
    use chrono::Timelike;
    let now = chrono::Local::now();
    let second = now.second() as u16;
    let pursuit = matches!(
        chrome,
        ClassicThemeChrome::NeedForSpeedLight | ClassicThemeChrome::NeedForSpeedDark
    );
    let (road, trail, ink) = if pursuit {
        (Color::from_rgb8(10, 23, 39), Color::from_rgb8(52, 201, 255), Color::WHITE)
    } else if chrome.is_dark() {
        (Color::from_rgb8(9, 16, 46), Color::from_rgb8(37, 235, 255), Color::WHITE)
    } else {
        (
            Color::from_rgb8(12, 62, 126),
            Color::from_rgb8(105, 244, 255),
            Color::from_rgb8(4, 32, 74),
        )
    };
    // One lap per minute. Keep the car and flag fixed in size as the track shrinks.
    let lane = |weight, color: Color| {
        container(Space::new().height(3)).width(Length::FillPortion(weight)).style(move |_| {
            container::Style { background: Some(color.into()), ..Default::default() }
        })
    };
    let track = if pursuit {
        // The cruiser closes the gap while both vehicles move toward the right.
        row![
            lane(2 * second + 1, trail),
            graphic(CRUISER, 68),
            lane(60 - second, Color::from_rgb8(255, 116, 36)),
            graphic(CAR, 86),
            lane(60 - second, Color::from_rgb8(65, 84, 107)),
        ]
    } else {
        row![
            lane(second + 1, trail),
            graphic(CAR, 86),
            lane(60 - second, Color::from_rgb8(89, 130, 178)),
            graphic(FLAG, 26),
        ]
    }
    .align_y(iced::Center);
    let asphalt =
        container(track).width(Length::Fill).padding([0, 8]).clip(true).style(move |_| {
            container::Style {
                background: Some(road.into()),
                border: iced::border::rounded(6),
                ..Default::default()
            }
        });
    let clock =
        text(now.format("%H:%M:%S").to_string()).font(iced::Font::MONOSPACE).size(18).color(ink);
    container(row![asphalt, clock].spacing(12).align_y(iced::Center))
        .padding([0, 12])
        .height(HEIGHT)
        .align_y(iced::Center)
        .style(move |_| chrome.titlebar_style())
        .into()
}

const CRUISER: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 68 28">
<path fill="#47ceff" d="M0 15l17-2v4zM26 3h6v3h-6z"/>
<path fill="#ff364b" d="M32 3h6v3h-6zM4 20l13-2v2z"/>
<path fill="#101926" stroke="#dceeff" d="M10 12l10-1 7-5h13l10 6 13 2 3 6-5 2H14z"/>
<path fill="#9de5ff" d="M24 11l5-4h3v4zm10 0V7h5l7 5z"/>
<path fill="white" d="M27 13h20l-3 8H28zM58 15l5 1 1 2h-5z"/>
<path fill="#115fb3" d="M33 14h7l-1 4-3 2-3-2z"/>
<g fill="#080c12" stroke="#b9d3e7"><circle cx="21" cy="21" r="5"/><circle cx="53" cy="21" r="5"/></g>
</svg>"##;

const CAR: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 86 28">
<defs><linearGradient id="paint" x2="0" y2="1">
<stop stop-color="#fff9bf"/><stop offset=".5" stop-color="#ffbc27"/><stop offset="1" stop-color="#fa5015"/>
</linearGradient></defs>
<path fill="#22dcff" d="M0 14l31-3v8zM7 21l27-3v3z"/>
<path fill="white" d="M9 15l23-1v3zM20 5h13l-2 3h-5l3 5h-4z"/>
<path fill="url(#paint)" d="M23 11l13-2 8-6h14l11 8 12 3 4 6-7 2H28l-6-4z"/>
<path fill="#092348" d="M40 10l6-5h5v5zm13 0V5h4l9 6zM43 19l20-5-6 5z"/>
<path fill="white" d="M73 14l8 1 2 3h-6zM27 12h11l-4 2h-7z"/>
<g fill="#081532" stroke="#a4eeff"><circle cx="36" cy="21" r="6"/><circle cx="70" cy="21" r="6"/></g>
<g fill="#dfedff"><circle cx="36" cy="21" r="3"/><circle cx="70" cy="21" r="3"/></g>
</svg>"##;

const FLAG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 26 28">
<path fill="white" d="M4 3h20v15H6v8H4z"/>
<path fill="#101631" d="M4 3h5v5H4zm10 0h5v5h-5zM9 8h5v5H9zm10 0h5v5h-5zM4 13h5v5H4zm10 0h5v5h-5z"/>
</svg>"##;

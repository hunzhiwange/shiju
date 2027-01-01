use super::{App, ClassicThemeChrome, Message, classic_theme_chrome};
use crate::app::{
    message::ViewMessage,
    page_history::{HistoryDirection, can_navigate},
};
#[cfg(not(target_arch = "wasm32"))]
use iced::widget::progress_bar;
use iced::{
    Border, Color, Element, Length,
    widget::{button, column, container, row, svg, text, tooltip},
};

pub(super) const HEIGHT: f32 = 52.0;
pub(super) const FRAME_MS: u64 = 50;
const BEAT_FRAMES: usize = 8;

pub(super) fn active(app: &App) -> bool {
    matches!(
        classic_theme_chrome(app),
        Some(ClassicThemeChrome::TtplayerClassicLight | ClassicThemeChrome::TtplayerClassicDark)
    )
}

fn key(
    path: &'static str,
    label: &str,
    action: Option<ViewMessage>,
    main: bool,
) -> Element<'static, Message> {
    let glyph = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20"><path fill="white" d="{path}"/></svg>"#
    );
    let size = if main { 34 } else { 26 };
    let control = button(
        container(svg::Svg::new(svg::Handle::from_memory(glyph.into_bytes())).width(16).height(16))
            .center(size),
    )
    .padding(0)
    .style(move |_, status| {
        let (top, bottom) = match status {
            button::Status::Disabled => (0xabbcca, 0x758696),
            button::Status::Pressed => (0x124987, 0x408ddd),
            button::Status::Hovered => (0x70dcff, 0x0060c6),
            _ if main => (0xffcd69, 0xe46509),
            _ => (0x6cbdfa, 0x11519a),
        };
        let color = |v: u32| Color::from_rgb8((v >> 16) as u8, (v >> 8) as u8, v as u8);
        button::Style {
            background: Some(iced::Background::Gradient(iced::Gradient::Linear(
                iced::gradient::Linear::new(iced::Degrees(180.0))
                    .add_stop(0.0, color(top))
                    .add_stop(1.0, color(bottom)),
            ))),
            border: Border { width: 1.0, radius: 18.0.into(), color: color(0x385b80) },
            ..Default::default()
        }
    })
    .on_press_maybe(action.map(|a| Message::View(Box::new(a))));
    tooltip(control, text(label.to_owned()).size(12), tooltip::Position::Bottom)
        .style(container::rounded_box)
        .into()
}

pub(super) fn panel(app: &App, chrome: ClassicThemeChrome) -> Element<'static, Message> {
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let history =
        |dir| can_navigate(app, dir, None).then_some(ViewMessage::NavigateHistory(dir, None));
    let controls = row![
        key("M3 4h2v12H3z M6 10L16 4v12z", i18n.__("返回"), history(HistoryDirection::Back), false),
        key(
            "M1 10L10 2l9 8h-3v8h-4v-6H8v6H4v-8z",
            i18n.__("返回首页"),
            Some(ViewMessage::GoHome),
            true
        ),
        key(
            "M15 4h2v12h-2z M14 10L4 4v12z",
            i18n.__("前进"),
            history(HistoryDirection::Forward),
            false
        ),
    ]
    .spacing(4)
    .align_y(iced::Center);

    let tabs = &app.navigation_tabs;
    let title = tabs
        .open_tabs
        .iter()
        .find(|tab| Some(&tab.id) == tabs.active_tab_id.as_ref())
        .map(|tab| {
            app.main_tabs
                .aliases
                .get(&tab.id)
                .cloned()
                .unwrap_or_else(|| desktop_i18n::other::tab_label(i18n, &tab.id, &tab.title))
        })
        .unwrap_or_else(|| i18n.__("首页").to_owned());
    let mint = Color::from_rgb8(115, 255, 181);
    #[cfg(not(target_arch = "wasm32"))]
    let elapsed = app.startup_started_at.elapsed();
    #[cfg(not(target_arch = "wasm32"))]
    let seconds = elapsed.as_secs();
    #[cfg(not(target_arch = "wasm32"))]
    let frame = (elapsed.as_millis() / u128::from(FRAME_MS)) as usize;
    #[cfg(target_arch = "wasm32")]
    let frame = 0usize;
    let lcd = row![].spacing(12).align_y(iced::Center);
    #[cfg(not(target_arch = "wasm32"))]
    let lcd = {
        let clock = text(format!("{:02}:{:02}", seconds / 60, seconds % 60))
            .font(iced::Font::MONOSPACE)
            .size(23)
            .color(mint);
        lcd.push(
            tooltip(clock, text(i18n.__("运行时间")).size(12), tooltip::Position::Bottom)
                .style(container::rounded_box),
        )
    };
    let mut spectrum = row![].spacing(2).height(26).align_y(iced::Bottom);
    let peaks = [8, 20, 14, 26, 11, 22, 9, 17, 25, 12, 19, 10, 23, 15, 24, 13];
    for i in 0..peaks.len() {
        let staggered_frame = frame + i % 4 * 2;
        let beat = staggered_frame / BEAT_FRAMES;
        let phase = staggered_frame % BEAT_FRAMES;
        let peak = peaks[(i + beat * 3) % peaks.len()];
        let pulse = [1.0, 0.85, 0.60, 0.40, 0.25, 0.18, 0.30, 0.45][phase];
        let h = 4.0 + (peak as f32 - 4.0) * pulse;
        spectrum = spectrum.push(container(iced::widget::Space::new().width(3).height(h)).style(
            move |_| container::Style {
                background: Some(if h > 20.0 { Color::from_rgb8(255, 198, 74) } else { mint }.into()),
                ..Default::default()
            },
        ));
    }
    let display = container(
        lcd.push(
            text(title)
                .size(14)
                .width(Length::Fill)
                .wrapping(iced::widget::text::Wrapping::None)
                .color(Color::WHITE),
        )
        .push(spectrum),
    )
    .height(34)
    .align_y(iced::Center)
    .padding([0, 10])
    .clip(true)
    .style(move |_| container::Style {
        background: Some(Color::from_rgb8(9, 32, 48).into()),
        border: Border {
            color: if chrome.is_dark() {
                Color::from_rgb8(64, 112, 139)
            } else {
                Color::from_rgb8(139, 178, 205)
            },
            width: 2.0,
            radius: 5.0.into(),
        },
        ..Default::default()
    });
    let screen = column![display].spacing(3);
    #[cfg(not(target_arch = "wasm32"))]
    let screen =
        screen.push(progress_bar(0.0..=60.0, (seconds % 60) as f32).girth(4).style(move |_| {
            progress_bar::Style {
                background: Color::from_rgb8(32, 62, 89).into(),
                bar: mint.into(),
                border: iced::border::rounded(2),
            }
        }));
    container(row![controls, screen].spacing(12).align_y(iced::Center))
        .padding([0, 12])
        .height(HEIGHT)
        .align_y(iced::Center)
        .style(move |_| chrome.titlebar_style())
        .into()
}

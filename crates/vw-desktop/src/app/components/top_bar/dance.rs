use super::{ClassicThemeChrome, Message};
use iced::{
    Color, Element, Length,
    widget::{Space, column, container, image, responsive, row, text},
};

pub(super) const BEAT_MS: u64 = 500;
const STEPS: [&str; 8] = ["←", "↑", "↓", "→", "↑", "←", "→", "↓"];

fn duel(chrome: ClassicThemeChrome) -> bool {
    matches!(chrome, ClassicThemeChrome::AuditionLight | ClassicThemeChrome::AuditionDark)
}

pub(super) fn active(chrome: ClassicThemeChrome) -> bool {
    duel(chrome)
        || matches!(chrome, ClassicThemeChrome::QqXuanwuLight | ClassicThemeChrome::QqXuanwuDark)
}

pub(super) fn height(chrome: ClassicThemeChrome) -> f32 {
    if duel(chrome) { 48.0 } else { 54.0 }
}

#[derive(Clone, Copy)]
struct Beat {
    index: usize,
    reply: bool,
}

impl Beat {
    fn at(ms: i64, battle: bool) -> Self {
        let tick = ms.div_euclid(BEAT_MS as i64).rem_euclid(16) as usize;
        Self { index: tick % STEPS.len(), reply: battle && tick >= STEPS.len() }
    }

    fn now(chrome: ClassicThemeChrome) -> Self {
        Self::at(chrono::Utc::now().timestamp_millis(), active(chrome))
    }

    fn stage_index(self) -> usize {
        self.index + if self.reply { STEPS.len() } else { 0 }
    }

    fn colors(self, chrome: ClassicThemeChrome) -> (Color, Color) {
        let rgb = Color::from_rgb8;
        match (duel(chrome), chrome.is_dark()) {
            (true, _) => {
                (rgb(8, 20, 49), if self.reply { rgb(84, 239, 255) } else { rgb(255, 158, 62) })
            }
            (false, true) => {
                (rgb(42, 18, 74), if self.reply { rgb(103, 241, 255) } else { rgb(255, 139, 210) })
            }
            (false, false) => {
                (rgb(255, 244, 251), if self.reply { rgb(42, 74, 175) } else { rgb(169, 22, 108) })
            }
        }
    }
}

pub(super) fn stage_beat(chrome: ClassicThemeChrome) -> Option<(usize, usize)> {
    matches!(chrome, ClassicThemeChrome::QqXuanwuLight | ClassicThemeChrome::QqXuanwuDark)
        .then(|| choreography(chrono::Utc::now().timestamp_millis()))
}

fn segment(color: Color, height: f32) -> Element<'static, Message> {
    container(Space::new())
        .width(Length::Fill)
        .height(height)
        .style(move |_| container::Style {
            background: Some(color.into()),
            border: iced::border::rounded(3),
            ..Default::default()
        })
        .into()
}

pub(super) fn composer_edge(chrome: ClassicThemeChrome) -> Element<'static, Message> {
    let beat = Beat::now(chrome);
    let (base, accent) = beat.colors(chrome);
    let mut meter = row![].spacing(3).align_y(iced::Center);
    for i in 0..STEPS.len() {
        let color = if i <= beat.index { accent } else { base.scale_alpha(0.55) };
        meter = meter.push(segment(color, if i == beat.index { 6.0 } else { 3.0 }));
    }
    container(container(meter).max_width(360).width(Length::Fill)).center_x(Length::Fill).into()
}

fn player(reply: bool, beat: Beat) -> Element<'static, Message> {
    let color = if reply { Color::from_rgb8(84, 239, 255) } else { Color::from_rgb8(255, 158, 62) };
    let active = beat.reply == reply;
    let mut bars = row![].width(54).spacing(2).align_y(iced::Bottom);
    for i in 0..8 {
        let level = if active { 4 + (beat.index * 5 + i * 3) % 13 } else { 3 };
        bars = bars.push(segment(color, level as f32));
    }
    container(
        column![
            text(if reply { "P2" } else { "P1" }).size(12).color(color),
            container(bars).height(16).align_y(iced::Bottom)
        ]
        .align_x(iced::Center),
    )
    .padding([3, 8])
    .style(move |_| container::Style {
        background: Some(Color::from_rgb8(8, 20, 49).into()),
        border: iced::border::rounded(6).width(1).color(if active {
            color
        } else {
            Color::TRANSPARENT
        }),
        ..Default::default()
    })
    .into()
}

pub(super) const FRAMES: usize = 96;
const PER_BEAT: usize = FRAMES / 8;
pub(super) const FRAME_MS: u64 = BEAT_MS / PER_BEAT as u64;

// Derive both clocks from the beat, so rounding the subscription period cannot drift.
pub(super) fn choreography(ms: i64) -> (usize, usize) {
    let beat = Beat::at(ms, true).stage_index();
    let sub = ms.rem_euclid(BEAT_MS as i64) as usize * PER_BEAT / BEAT_MS as usize;
    (beat, beat % 8 * PER_BEAT + sub)
}

fn pose(right: bool, (beat, tick): (usize, usize)) -> usize {
    if right == (beat >= 8) {
        tick
    } else {
        // A two-beat step and return while the other dancer leads.
        let phase = tick % (2 * PER_BEAT);
        phase.min(2 * PER_BEAT - phase)
    }
}

pub(super) fn sprite(handle: &image::Handle, frame: usize) -> image::Image<image::Handle> {
    let frame = frame as u32;
    image(handle.clone()).crop(iced::Rectangle {
        x: frame % 12 * 160,
        y: frame / 12 * 208,
        width: 160,
        height: 208,
    })
}

pub(crate) fn dancer(
    sheets: &[image::Handle; 2],
    right: bool,
    timing: (usize, usize),
) -> image::Image<image::Handle> {
    sprite(&sheets[right as usize], pose(right, timing))
}

fn avatar(right: bool) -> image::Image<image::Handle> {
    static ART: std::sync::LazyLock<image::Handle> = std::sync::LazyLock::new(|| {
        image::Handle::from_bytes(include_bytes!("xuanwu.webp").as_slice())
    });
    image(ART.clone()).crop(iced::Rectangle {
        x: if right { 595 } else { 83 },
        y: 75,
        width: 346,
        height: 346,
    })
}

fn soloist(
    sheets: &[image::Handle; 2],
    right: bool,
    beat: Beat,
    wide: bool,
) -> Element<'static, Message> {
    let lit = beat.reply == right;
    let color =
        if right { Color::from_rgb8(99, 224, 255) } else { Color::from_rgb8(255, 146, 209) };
    let mut card = row![
        avatar(right).width(38).height(38),
        dancer(sheets, right, choreography(chrono::Utc::now().timestamp_millis()))
            .width(34)
            .height(42)
    ]
    .spacing(7)
    .align_y(iced::Center);
    if wide {
        let count = if lit { beat.index + 1 } else { 0 };
        let mut bars = row![].spacing(2).width(70);
        for i in 0..8 {
            bars = bars.push(segment(if i < count { color } else { color.scale_alpha(0.24) }, 5.0));
        }
        card = card.push(
            column![text(if right { "02  AZURE" } else { "01  ROSE" }).size(12).color(color), bars]
                .spacing(5),
        );
    }
    container(card)
        .padding([3, 6])
        .style(move |_| container::Style {
            background: Some(Color::from_rgb8(30, 17, 59).into()),
            border: iced::border::rounded(10).width(2).color(if lit {
                color
            } else {
                color.scale_alpha(0.25)
            }),
            ..Default::default()
        })
        .into()
}

pub(super) fn panel(app: &super::App, chrome: ClassicThemeChrome) -> Element<'static, Message> {
    let beat = Beat::now(chrome);
    let (base, accent) = beat.colors(chrome);
    let battle = duel(chrome);
    let sheets = (!battle)
        .then(|| desktop_theme::dance_sheets(app.appearance.active_theme_skin.as_ref(), false));
    let h = height(chrome);
    responsive(move |size| {
        let show_players = battle && size.width >= 490.0;
        if battle {
            let phase = chrono::Utc::now().timestamp_millis().rem_euclid(BEAT_MS as i64) as f32
                / BEAT_MS as f32;
            let width = (size.width - if show_players { 172.0 } else { 8.0 }).clamp(1.0, 248.0);
            let mut rail = iced::widget::stack![].width(width).height(40).clip(true);
            for n in 0..10 {
                let x = width / 2.0 + (n as f32 - 4.0) * 32.0 - phase * 32.0 - 14.0;
                if x < 0.0 || x + 28.0 > width {
                    continue;
                }
                let i = (beat.index + n + 4) % STEPS.len();
                let glyph = STEPS[if beat.reply { 7 - i } else { i }];
                let on_target = n == 4 && phase < 0.18;
                let note =
                    container(text(glyph).size(18).color(if on_target { base } else { accent }))
                        .center_x(28)
                        .center_y(28)
                        .style(move |_| container::Style {
                            background: Some(if on_target { accent } else { base }.into()),
                            border: iced::border::rounded(4).width(1).color(accent),
                            ..Default::default()
                        });
                rail = rail.push(iced::widget::pin(note).x(x).y(6.0));
            }
            let gate =
                container(Space::new().width(32).height(36)).style(move |_| container::Style {
                    border: iced::border::rounded(5).width(2).color(Color::WHITE),
                    ..Default::default()
                });
            let rail = rail.push(iced::widget::pin(gate).x((width / 2.0 - 16.0).max(0.0)).y(2.0));
            let content = if show_players {
                row![player(false, beat), rail, player(true, beat)].spacing(12)
            } else {
                row![rail]
            };
            return container(content.align_y(iced::Center))
                .center_x(Length::Fill)
                .center_y(h)
                .style(move |_| chrome.titlebar_style())
                .into();
        }
        let portraits = size.width >= 335.0;
        let wide = size.width >= 700.0;
        let reserved = if portraits { if wide { 400.0 } else { 250.0 } } else { 36.0 };
        let width = ((size.width - reserved) / 8.0).clamp(1.0, 32.0);
        let mut lane = row![].spacing(5).align_y(iced::Center);
        for index in 0..STEPS.len() {
            let arrow = STEPS[if beat.reply { 7 - index } else { index }];
            let lit = index == beat.index;
            let (ink, fill) = if lit { (base, accent) } else { (accent, base) };
            lane = lane.push(
                container(text(arrow).size(if width < 20.0 { 12 } else { 18 }).color(ink))
                    .center_x(width)
                    .center_y(if lit { 30 } else { 24 })
                    .style(move |_| container::Style {
                        background: Some(fill.into()),
                        border: iced::border::rounded(8).width(1).color(accent),
                        ..Default::default()
                    }),
            );
        }
        let content = if let Some(sheets) = sheets.as_ref().filter(|_| portraits) {
            row![soloist(sheets, false, beat, wide), lane, soloist(sheets, true, beat, wide)]
                .spacing(10)
                .align_y(iced::Center)
        } else {
            lane
        };
        container(content)
            .center_x(Length::Fill)
            .center_y(h)
            .clip(true)
            .style(move |_| chrome.titlebar_style())
            .into()
    })
    .height(h)
    .into()
}

#[cfg(test)]
#[path = "dance_tests.rs"]
mod tests;

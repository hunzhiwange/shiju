use std::fmt::Write as _;
use std::sync::LazyLock;

use iced::widget::{Container, Space, Svg, container, svg};
use iced::{Color, border};

pub const ACTIVITY_ANIMATION_INTERVAL_MS: u64 = 90;

pub const STATUS_SPINNER_FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

pub const EXPLORE_SUMMARY_FLIP_DURATION_MS: u64 = 1_100;

pub fn spinner_frame(frame: usize) -> &'static str {
    STATUS_SPINNER_FRAMES[frame % STATUS_SPINNER_FRAMES.len()]
}

static SPINNER_ICONS: LazyLock<[svg::Handle; STATUS_SPINNER_FRAMES.len()]> = LazyLock::new(|| {
    STATUS_SPINNER_FRAMES.map(|frame| {
        let dots = frame.chars().next().expect("spinner frame has one character") as u32 - 0x2800;
        let mut source =
            String::from(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 7 10">"#);
        for (bit, (x, y)) in
            [(2, 2), (2, 5), (2, 8), (5, 2), (5, 5), (5, 8)].into_iter().enumerate()
        {
            if dots & (1 << bit) != 0 {
                write!(source, r#"<circle cx="{x}" cy="{y}" r="1"/>"#)
                    .expect("writing to a string succeeds");
            }
        }
        source.push_str("</svg>");
        svg::Handle::from_memory(source.into_bytes())
    })
});

pub fn activity_spinner(frame: usize, size: f32) -> Svg<'static> {
    svg(SPINNER_ICONS[frame % SPINNER_ICONS.len()].clone()).width(size * 0.7).height(size)
}

pub fn session_spinner(frame: usize, size: f32, color: Color) -> Svg<'static> {
    activity_spinner(frame, size).style(move |_, _| svg::Style { color: Some(color) })
}

pub fn session_running_dot<Message: 'static>(color: Color) -> Container<'static, Message> {
    container(Space::new())
        .width(8)
        .height(8)
        .style(move |_| container::background(color).border(border::rounded(4)))
}

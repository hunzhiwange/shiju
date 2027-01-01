use iced::widget::container;
use iced::{Element, Length, Theme};

use super::super::handles::{HResizeHandle, TopBorderCover};
use super::styles::{right_column_inner_style, work_surface_style};

pub fn right_column_chrome<'a, Message: 'a>(
    right_column: Element<'a, Message>,
    corner_radius: f32,
    work_mode: bool,
) -> Element<'a, Message> {
    container(right_column)
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .style(move |theme: &Theme| {
            let mut style = right_column_inner_style(theme, corner_radius);
            if work_mode {
                style.background = work_surface_style(theme).background;
            }
            style
        })
        .into()
}

pub fn right_column_chrome_transparent<'a, Message: 'a>(
    right_column: Element<'a, Message>,
    corner_radius: f32,
) -> Element<'a, Message> {
    container(right_column)
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .style(move |theme: &Theme| {
            let mut style = right_column_inner_style(theme, corner_radius);
            style.background = None;
            style
        })
        .into()
}

fn overlay_divider_width(spacing: f32) -> f32 {
    (HResizeHandle::HIT_WIDTH - spacing).max(1.0)
}

pub fn overlay_divider<'a, Message: 'a>(spacing: f32) -> Element<'a, Message> {
    container(TopBorderCover)
        .width(Length::Fixed(overlay_divider_width(spacing)))
        .height(Length::Fill)
        .into()
}
#[cfg(test)]
#[path = "chrome_tests.rs"]
mod chrome_tests;

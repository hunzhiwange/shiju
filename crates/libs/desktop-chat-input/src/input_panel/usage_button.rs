use iced::widget::tooltip::Position;
use iced::widget::{button, canvas, column, container, text, tooltip};
use iced::{Color, Element, Length, Theme};

use super::surface_styles::{
    BOTTOM_BAR_ICON_BUTTON_SIZE, round_icon_button_style, tooltip_dark_style,
};
use super::usage::{
    UsageRing, get_usage_details, get_usage_rate_percent,
};
use desktop_chat_view::header_usage::context_usage_labels;
use desktop_i18n::I18n;
#[derive(Debug, Clone)]
pub enum Message { OpenUsage }

pub fn usage_button(input: super::usage::Input<'_>, i18n: I18n) -> Element<'static, Message> {
    let (input_tokens, context_limit, estimated_cost, total_tokens) = get_usage_details(input);
    let input_limit = input.model.as_ref().map(|info| info.input_limit).unwrap_or(0);
    let usage_percent = (input_limit > 0).then(|| get_usage_rate_percent(input));
    let [input_label, context_label, usage_label] =
        context_usage_labels(i18n, input_tokens, input_limit, context_limit, usage_percent);

    let usage_ring = canvas(UsageRing { percent: usage_percent })
        .width(Length::Fixed(22.0))
        .height(Length::Fixed(22.0));

    let usage_tip = container(
        column![
            text(input_label)
            .size(12)
            .style(|_theme: &Theme| iced::widget::text::Style { color: Some(Color::WHITE) }),
            text(context_label)
            .size(12)
            .style(|_theme: &Theme| iced::widget::text::Style { color: Some(Color::WHITE) }),
            text(usage_label)
            .size(12)
            .style(|_theme: &Theme| {
                iced::widget::text::Style { color: Some(Color::from_rgb8(255, 225, 80)) }
            }),
            text(
                desktop_i18n::__!(
                    i18n,
                    "累计 Token: %d",
                    total_tokens
                )
                .expect("valid input usage template")
            )
            .size(12)
            .style(|_theme: &Theme| {
                iced::widget::text::Style { color: Some(Color::WHITE.scale_alpha(0.9)) }
            }),
            text(
                desktop_i18n::__!(
                    i18n,
                    "预估成本: $%.4f",
                    estimated_cost
                )
                .expect("valid input usage template")
            )
            .size(12)
            .style(|_theme: &Theme| {
                iced::widget::text::Style { color: Some(Color::WHITE.scale_alpha(0.9)) }
            }),
            if input.model.as_ref().is_some_and(|info| info.limit_is_default) {
                text(i18n.__("限制：使用保守默认值"))
                    .size(12)
                    .style(|_theme: &Theme| iced::widget::text::Style {
                        color: Some(Color::from_rgb8(255, 225, 80)),
                    })
            } else {
                text("").size(12)
            },
        ]
        .spacing(4),
    )
    .style(tooltip_dark_style)
    .padding([8, 10]);

    let usage_btn = button(
        container(usage_ring)
            .width(Length::Fixed(BOTTOM_BAR_ICON_BUTTON_SIZE))
            .height(Length::Fixed(BOTTOM_BAR_ICON_BUTTON_SIZE))
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center),
    )
    .padding(0)
    .style(|theme: &Theme, status| round_icon_button_style(theme, status, true))
    .on_press(Message::OpenUsage);

    tooltip(usage_btn, usage_tip, Position::Top).into()
}

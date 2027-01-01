use super::styles::fallback_glass_tokens;
use crate::presentation::{chat_secondary_text_color, is_dark_theme};
use desktop_ui_controls::glass::{GlassElevation, ResolvedGlassTokens, glass_container_style};
use iced::gradient;
use iced::widget::{Space, button, column, container, row, text};
use iced::{Alignment, Background, Border, Color, Degrees, Element, Gradient, Length, Theme};

fn mix_color(from: Color, to: Color, factor: f32) -> Color {
    let t = factor.clamp(0.0, 1.0);
    Color {
        r: from.r + (to.r - from.r) * t,
        g: from.g + (to.g - from.g) * t,
        b: from.b + (to.b - from.b) * t,
        a: from.a + (to.a - from.a) * t,
    }
}

pub fn pending_permission_badge_style(theme: &Theme) -> container::Style {
    let is_dark = is_dark_theme(theme);
    container::Style {
        background: Some(Background::Color(if is_dark {
            Color::from_rgba8(245, 158, 11, 0.16)
        } else {
            Color::from_rgba8(245, 158, 11, 0.14)
        })),
        border: Border {
            width: 1.0,
            color: if is_dark {
                Color::from_rgba8(245, 158, 11, 0.42)
            } else {
                Color::from_rgba8(217, 157, 42, 0.52)
            },
            radius: 999.0.into(),
        },
        text_color: Some(chat_secondary_text_color(theme)),
        ..Default::default()
    }
}

pub fn permission_card_surface_style(theme: &Theme, is_active: bool) -> container::Style {
    permission_card_surface_style_with_tokens(theme, is_active, None)
}

pub fn permission_card_surface_style_with_tokens(
    theme: &Theme,
    is_active: bool,
    tokens: Option<&ResolvedGlassTokens>,
) -> container::Style {
    let resolved = tokens.cloned().unwrap_or_else(|| fallback_glass_tokens(theme));
    if !is_active {
        return glass_container_style(&resolved, GlassElevation::Card, 14.0);
    }

    let amber = Color::from_rgb8(245, 158, 11);
    let top = mix_color(resolved.glass_card_top, amber, if resolved.is_dark { 0.14 } else { 0.10 });
    let bottom =
        mix_color(resolved.glass_card_bottom, amber, if resolved.is_dark { 0.10 } else { 0.08 });
    let border_color = if resolved.is_dark {
        Color::from_rgba8(234, 179, 8, 0.50)
    } else {
        Color::from_rgba8(217, 157, 42, 0.62)
    };
    let fill = Background::Gradient(Gradient::Linear(
        gradient::Linear::new(Degrees(180.0)).add_stop(0.0, top).add_stop(1.0, bottom),
    ));

    container::Style {
        text_color: Some(resolved.text_primary),
        background: Some(fill),
        border: Border { width: 1.0, color: border_color, radius: 14.0.into() },
        shadow: resolved.shadow_card,
        ..Default::default()
    }
}

fn pending_permission_tool_badge<'a, M: Clone + 'static>(
    label: String,
    on_press: Option<M>,
) -> Element<'a, M> {
    let label = text(label).size(11).style(|theme: &Theme| iced::widget::text::Style {
        color: Some(if is_dark_theme(theme) {
            Color::from_rgba8(255, 235, 177, 0.96)
        } else {
            Color::from_rgba8(142, 103, 16, 1.0)
        }),
    });

    let content = container(label)
        .padding([2, 8])
        .style(|theme: &Theme| pending_permission_badge_style(theme));

    if let Some(on_press) = on_press {
        button(content)
            .padding(0)
            .style(|theme: &Theme, _status| iced::widget::button::Style {
                background: None,
                border: Border::default(),
                text_color: pending_permission_badge_style(theme)
                    .text_color
                    .unwrap_or_else(|| chat_secondary_text_color(theme)),
                ..Default::default()
            })
            .on_press(on_press)
            .into()
    } else {
        content.into()
    }
}

pub fn wrap_pending_permission_tool_card<'a, M: Clone + 'static>(
    content: Element<'a, M>,
    label: String,
    on_press: Option<M>,
    is_active: bool,
) -> Element<'a, M> {
    let card = column![
        row![
            container(Space::new()).width(Length::Fill),
            pending_permission_tool_badge(label, on_press)
        ]
        .align_y(Alignment::Center),
        content
    ]
    .spacing(6);

    if is_active {
        container(card)
            .padding([6, 8])
            .width(Length::Fill)
            .style(|theme: &Theme| permission_card_surface_style(theme, true))
            .into()
    } else {
        card.into()
    }
}

pub fn should_highlight_pending_permission_tool(
    matched_request_id: Option<&str>,
    current_request_id: Option<&str>,
    matches_permission_tool: bool,
) -> bool {
    matches_permission_tool
        || matched_request_id.zip(current_request_id).is_some_and(
            |(matched_request_id, current_request_id)| matched_request_id == current_request_id,
        )
}

use desktop_assets::assets::{self, Icon};
use desktop_ui_controls::glass::{
    GlassElevation, ResolvedGlassTokens, VisualQualityMode, glass_container_style,
    resolve_glass_tokens,
};
use iced::widget::button;
use iced::widget::svg::{self, Svg};
use iced::{Background, Border, Color, Element, Length, Shadow, Theme};

pub const STATUS_BAR_HEIGHT: f32 = 30.0;

#[cfg(test)]
fn is_dark_theme(theme: &Theme) -> bool {
    let palette = theme.palette();
    palette.background.r + palette.background.g + palette.background.b < 1.5
}

fn default_glass_tokens(theme: &Theme) -> ResolvedGlassTokens {
    resolve_glass_tokens(theme, None, VisualQualityMode::Balanced, false, false)
}

pub fn status_bar_glass_style(tokens: &ResolvedGlassTokens) -> iced::widget::container::Style {
    let mut style = glass_container_style(tokens, GlassElevation::Sidebar, 0.0);
    style.text_color = Some(tokens.text_muted);
    style.border = Border { width: 1.0, color: tokens.hairline, radius: 0.0.into() };
    style.shadow = Shadow::default();
    style
}

pub fn status_bar_style(theme: &Theme) -> iced::widget::container::Style {
    status_bar_glass_style(&default_glass_tokens(theme))
}

pub fn notification_button<'a>(
    count: usize,
) -> Element<'a, super::components::notification::Message> {
    notification_button_with_glass(count, None)
}

pub fn notification_button_with_glass<'a>(
    count: usize,
    glass_tokens: Option<&ResolvedGlassTokens>,
) -> Element<'a, super::components::notification::Message> {
    let muted_color = glass_tokens.map(|tokens| tokens.text_muted);
    let hover_bg = glass_tokens.map(|tokens| tokens.sidebar_hover_pill);
    let active_bg = glass_tokens.map(|tokens| tokens.sidebar_active_pill);

    let icon: Element<'_, super::components::notification::Message> =
        Svg::new(assets::get_icon(Icon::Bell))
            .width(Length::Fixed(13.0))
            .height(Length::Fixed(13.0))
            .style(move |theme: &Theme, _status| {
                let color = if count > 0 {
                    theme.extended_palette().warning.base.color
                } else {
                    muted_color.unwrap_or_else(|| default_glass_tokens(theme).text_muted)
                };
                svg::Style { color: Some(color) }
            })
            .into();

    let count_el: Element<'_, super::components::notification::Message> = if count > 0 {
        iced::widget::text(count.to_string())
            .size(11)
            .style(move |theme: &iced::Theme| {
                let p = theme.extended_palette();
                iced::widget::text::Style { color: Some(p.warning.base.color) }
            })
            .into()
    } else {
        iced::widget::Space::new()
            .width(iced::Length::Fixed(0.0))
            .height(iced::Length::Fixed(0.0))
            .into()
    };

    button(iced::widget::row![icon, count_el].spacing(4).align_y(iced::Alignment::Center))
        .padding([3, 6])
        .on_press(super::components::notification::Message::Notification(
            super::components::notification::NotificationMessage::ToggleExpanded,
        ))
        .style(move |theme: &iced::Theme, status| {
            let muted = muted_color.unwrap_or_else(|| default_glass_tokens(theme).text_muted);
            let background = match status {
                iced::widget::button::Status::Hovered => Some(Background::Color(
                    hover_bg.unwrap_or_else(|| default_glass_tokens(theme).sidebar_hover_pill),
                )),
                iced::widget::button::Status::Pressed => Some(Background::Color(
                    active_bg.unwrap_or_else(|| default_glass_tokens(theme).sidebar_active_pill),
                )),
                _ => None,
            };
            iced::widget::button::Style {
                background,
                border: Border { width: 0.0, color: Color::TRANSPARENT, radius: 6.0.into() },
                text_color: muted,
                ..Default::default()
            }
        })
        .into()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn view<'a, M: 'a>(
    account: Element<'a, M>,
    quota: Option<Element<'a, M>>,
    update: Option<Element<'a, M>>,
    lsp_content: Element<'a, M>,
    project_terminal: Element<'a, M>,
    notification: Element<'a, M>,
) -> Element<'a, M> {
    view_with_glass(account, quota, update, lsp_content, project_terminal, notification, None)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn view_with_glass<'a, M: 'a>(
    account: Element<'a, M>,
    quota: Option<Element<'a, M>>,
    update: Option<Element<'a, M>>,
    lsp_content: Element<'a, M>,
    project_terminal: Element<'a, M>,
    notification: Element<'a, M>,
    glass_tokens: Option<&ResolvedGlassTokens>,
) -> Element<'a, M> {
    let content = iced::widget::row![account]
        .extend(quota)
        .extend(update)
        .push(lsp_content)
        .push(iced::widget::Space::new().width(iced::Length::Fill))
        .push(project_terminal)
        .push(notification)
        .align_y(iced::Alignment::Center)
        .spacing(10);

    let bar = iced::widget::container(content)
        .width(iced::Length::Fill)
        .height(iced::Length::Fixed(STATUS_BAR_HEIGHT))
        .padding([2, 8]);
    if let Some(tokens) = glass_tokens {
        let style = status_bar_glass_style(tokens);
        bar.style(move |_| style).into()
    } else {
        bar.style(status_bar_style).into()
    }
}

#[cfg(target_arch = "wasm32")]
pub fn view<'a, M: 'a>(
    account: Element<'a, M>,
    quota: Option<Element<'a, M>>,
    update: Option<Element<'a, M>>,
    lsp_content: Element<'a, M>,
    notification: Element<'a, M>,
) -> Element<'a, M> {
    view_with_glass(account, quota, update, lsp_content, notification, None)
}

#[cfg(target_arch = "wasm32")]
pub fn view_with_glass<'a, M: 'a>(
    account: Element<'a, M>,
    quota: Option<Element<'a, M>>,
    update: Option<Element<'a, M>>,
    lsp_content: Element<'a, M>,
    notification: Element<'a, M>,
    glass_tokens: Option<&ResolvedGlassTokens>,
) -> Element<'a, M> {
    let _ = lsp_content;
    let content = iced::widget::row![account]
        .extend(quota)
        .extend(update)
        .push(iced::widget::Space::new().width(iced::Length::Fill))
        .push(notification)
        .spacing(10)
        .align_y(iced::Alignment::Center);
    let bar = iced::widget::container(content)
        .width(iced::Length::Fill)
        .height(iced::Length::Fixed(STATUS_BAR_HEIGHT))
        .padding([0, 12])
        .align_y(iced::alignment::Vertical::Center);
    if let Some(tokens) = glass_tokens {
        let style = status_bar_glass_style(tokens);
        bar.style(move |_| style).into()
    } else {
        bar.style(status_bar_style).into()
    }
}

#[cfg(test)]
#[path = "status_bar_tests.rs"]
mod tests;

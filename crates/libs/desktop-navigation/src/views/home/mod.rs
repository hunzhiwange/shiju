pub mod common;
pub mod header;
pub mod recent;

use desktop_ui_controls::glass::ResolvedGlassTokens;
use iced::widget::{column, container};
use iced::{Background, Color, Element, Length, Theme};

#[derive(Debug, Clone)]
pub enum Message {
    Header(header::Message),
    Recent(recent::Message),
}

pub fn view<'a, M: 'a>(
    state: &recent::State<'a>,
    scroll_id: iced::widget::Id,
    search: Element<'a, M>,
    map: fn(Message) -> M,
) -> Element<'a, M> {
    view_with_glass(state, scroll_id, search, None, map)
}

pub fn view_with_glass<'a, M: 'a>(
    state: &recent::State<'a>,
    scroll_id: iced::widget::Id,
    search: Element<'a, M>,
    glass_tokens: Option<&ResolvedGlassTokens>,
    map: fn(Message) -> M,
) -> Element<'a, M> {
    let header = header::render_with_glass(
        desktop_i18n::I18n::new(state.desktop_locale),
        scroll_id,
        search,
        glass_tokens,
        move |event| map(Message::Header(event)),
    );
    let body = recent::render_body_with_glass(state, glass_tokens)
        .map(move |event| map(Message::Recent(event)));
    let root = container(column![header, body].width(Length::Fill).height(Length::Fill));
    if let Some(tokens) = glass_tokens {
        let style = home_container_glass_style(tokens);
        root.style(move |_| style).into()
    } else {
        root.style(home_container_style).into()
    }
}

fn home_container_glass_style(tokens: &ResolvedGlassTokens) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(Background::Color(tokens.canvas_bg)),
        text_color: Some(tokens.text_primary),
        ..Default::default()
    }
}

fn home_container_style(theme: &Theme) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(Background::Color(if common::is_dark_theme(theme) {
            theme.extended_palette().background.base.color.scale_alpha(0.96)
        } else {
            Color::from_rgba8(246, 248, 252, 0.98)
        })),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests;

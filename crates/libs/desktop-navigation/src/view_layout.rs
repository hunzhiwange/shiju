pub const MIN_WORK_SIDEBAR_WIDTH: f32 = 220.0;
pub const MAX_WORK_SIDEBAR_WIDTH: f32 = 520.0;
pub const MIN_WORK_SPLIT_RATIO: f32 = 0.25;
pub const MAX_WORK_SPLIT_RATIO: f32 = 0.75;

pub fn drag_value(
    anchor: &mut Option<f32>,
    position: f32,
    start: f32,
    scale: f32,
    min: f32,
    max: f32,
) -> Option<f32> {
    let Some(origin) = *anchor else {
        *anchor = Some(position);
        return None;
    };
    Some((start + (position - origin) / scale).clamp(min, max))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlobalCommand {
    Search,
    Copy,
}

pub fn global_command(
    key: &iced::keyboard::Key,
    modifiers: iced::keyboard::Modifiers,
) -> Option<GlobalCommand> {
    if !modifiers.command() {
        return None;
    }
    match key {
        iced::keyboard::Key::Character(c) if c.eq_ignore_ascii_case("p") => {
            Some(GlobalCommand::Search)
        }
        iced::keyboard::Key::Character(c) if c.eq_ignore_ascii_case("c") => {
            Some(GlobalCommand::Copy)
        }
        _ => None,
    }
}

#[cfg(test)]
#[path = "view_layout_tests.rs"]
mod tests;

use desktop_ui_controls::glass::{
    GlassElevation, ResolvedGlassTokens, VisualQualityMode, glass_container_style,
    resolve_glass_tokens, specular_rim_overlay,
};
use desktop_ui_controls::system_settings_common::{
    primary_action_btn_style, settings_inactive_view,
};

pub fn error_modal_card_glass_style(
    tokens: &ResolvedGlassTokens,
) -> iced::widget::container::Style {
    glass_container_style(tokens, GlassElevation::Elevated, tokens.radius_lg.max(16.0))
}

pub fn error_modal_card_style(theme: &iced::Theme) -> iced::widget::container::Style {
    let tokens = resolve_glass_tokens(theme, None, VisualQualityMode::Balanced, false, false);
    error_modal_card_glass_style(&tokens)
}

pub fn error_modal_backdrop_glass_style(
    tokens: &ResolvedGlassTokens,
) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(iced::Background::Color(tokens.modal_backdrop)),
        ..Default::default()
    }
}

pub fn error_modal_backdrop_style(theme: &iced::Theme) -> iced::widget::container::Style {
    let tokens = resolve_glass_tokens(theme, None, VisualQualityMode::Balanced, false, false);
    error_modal_backdrop_glass_style(&tokens)
}

pub fn with_error<'a, M: Clone + 'static>(
    content: iced::Element<'a, M>,
    i18n: desktop_i18n::I18n,
    error: String,
    close: M,
) -> iced::Element<'a, M> {
    with_error_with_glass(content, i18n, error, close, None)
}

pub fn with_error_with_glass<'a, M: Clone + 'static>(
    content: iced::Element<'a, M>,
    i18n: desktop_i18n::I18n,
    error: String,
    close: M,
    tokens: Option<&ResolvedGlassTokens>,
) -> iced::Element<'a, M> {
    use iced::widget::scrollable::{Direction, Scrollbar};
    use iced::widget::{
        Space, Stack, button, column, container, mouse_area, opaque, row, scrollable, text,
        text::Wrapping,
    };
    use iced::{Color, Length};

    let body = scrollable(
        container(text(error).size(14).width(Length::Fill).wrapping(Wrapping::WordOrGlyph))
            .padding([0, 7])
            .width(Length::Fill),
    )
    .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)))
    .width(Length::Fill);

    let card_inner = column![
        container(text(i18n.__("操作失败")).size(20).color(Color::from_rgb(0.86, 0.2, 0.2)))
            .padding([0, 7]),
        container(body).max_height(260),
        container(
            row![
                Space::new().width(Length::Fill),
                button(text(i18n.__("知道了")).size(14))
                    .on_press(close)
                    .padding([8, 14])
                    .style(primary_action_btn_style)
            ]
            .align_y(iced::Alignment::Center),
        )
        .padding([0, 7]),
    ]
    .spacing(12);

    let card_base = container(card_inner).width(Length::Fixed(560.0)).padding([18, 16]);
    let card: iced::Element<'a, M> = if let Some(tokens) = tokens {
        let radius = tokens.radius_lg.max(16.0);
        let style = error_modal_card_glass_style(tokens);
        let styled = card_base.style(move |_| style);
        if tokens.specular_top.a > 0.001 {
            Stack::new()
                .push(styled)
                .push(specular_rim_overlay(tokens, GlassElevation::Elevated, radius))
                .into()
        } else {
            styled.into()
        }
    } else {
        card_base.style(error_modal_card_style).into()
    };

    let backdrop_container = container(Space::new().width(Length::Fill).height(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill);
    let backdrop_container = if let Some(tokens) = tokens {
        let style = error_modal_backdrop_glass_style(tokens);
        backdrop_container.style(move |_| style)
    } else {
        backdrop_container.style(error_modal_backdrop_style)
    };
    let backdrop = opaque(mouse_area(backdrop_container));
    let centered = opaque(
        container(card)
            .padding(12)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    );

    iced::widget::stack![settings_inactive_view(content), iced::widget::stack![backdrop, centered]]
        .into()
}

#[path = "view_layout_drag.rs"]
pub mod drag;

pub fn with_notifications<'a, M: Clone + 'static>(
    main_view: iced::Element<'a, M>,
    notifications: iced::Element<'a, M>,
) -> iced::Element<'a, M> {
    iced::widget::stack![
        main_view,
        iced::widget::container(notifications)
            .width(iced::Length::Fill)
            .height(iced::Length::Fill)
            .align_x(iced::alignment::Horizontal::Right)
            .align_y(iced::alignment::Vertical::Bottom)
            .padding(iced::Padding::default().top(0).right(8).bottom(32).left(0))
    ]
    .into()
}

pub fn with_toast<'a, M: Clone + 'static>(
    content: iced::Element<'a, M>,
    toast: iced::Element<'a, M>,
    toast_bottom: u16,
    alignment: iced::alignment::Horizontal,
) -> iced::Element<'a, M> {
    let toast_layer: iced::Element<'a, M> = iced::widget::column![
        iced::widget::Space::new().height(iced::Length::Fill),
        iced::widget::container(toast)
            .width(iced::Length::Fill)
            .height(iced::Length::Shrink)
            .align_x(alignment)
            .padding(iced::Padding::default().right(12).bottom(toast_bottom as f32).left(12))
    ]
    .width(iced::Length::Fill)
    .height(iced::Length::Fill)
    .into();

    iced::widget::stack![content, toast_layer].into()
}

pub fn wallpaper_scrim_color(canvas_bg: iced::Color, is_frosted: bool) -> iced::Color {
    let is_dark = (0.2126 * canvas_bg.r + 0.7152 * canvas_bg.g + 0.0722 * canvas_bg.b) < 0.5;
    let scrim_alpha = if is_frosted {
        if is_dark { 0.44 } else { 0.42 }
    } else if is_dark {
        0.58
    } else {
        0.54
    };
    let alpha = (canvas_bg.a * scrim_alpha).clamp(0.18, 0.72);
    iced::Color { a: alpha, ..canvas_bg }
}

pub fn with_frosted_wallpaper<'a, M: Clone + 'static>(
    content: iced::Element<'a, M>,
    raw_path: Option<&std::path::PathBuf>,
    frosted_handle: Option<iced::widget::image::Handle>,
    canvas_scrim: Option<iced::Color>,
) -> iced::Element<'a, M> {
    use iced::widget::Image;
    use iced::widget::image::Handle as ImageHandle;
    use iced::{ContentFit, Length};

    let selected = if let Some(handle) = frosted_handle {
        Some((handle, true))
    } else {
        raw_path.map(|path| (ImageHandle::from_path(path.clone()), false))
    };

    let Some((handle, is_frosted)) = selected else {
        return content;
    };

    let wallpaper: iced::Element<'a, M> = iced::widget::container(
        Image::new(handle).content_fit(ContentFit::Cover).width(Length::Fill).height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .into();

    if let Some(scrim_base) = canvas_scrim {
        let scrim = wallpaper_scrim_color(scrim_base, is_frosted);
        let scrim_layer: iced::Element<'a, M> = iced::widget::container(
            iced::widget::Space::new().width(Length::Fill).height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| iced::widget::container::Style {
            background: Some(iced::Background::Color(scrim)),
            ..Default::default()
        })
        .into();
        iced::widget::stack![wallpaper, scrim_layer, content].into()
    } else {
        iced::widget::stack![wallpaper, content].into()
    }
}

pub fn with_wallpaper<'a, M: Clone + 'static>(
    content: iced::Element<'a, M>,
    path: Option<&std::path::PathBuf>,
) -> iced::Element<'a, M> {
    with_frosted_wallpaper(content, path, None, None)
}

#[cfg(target_os = "macos")]
#[path = "view_layout_link_preview.rs"]
pub mod link_preview;

#[cfg(test)]
#[path = "host_module_43_tests.rs"]
mod host_module_43_tests;

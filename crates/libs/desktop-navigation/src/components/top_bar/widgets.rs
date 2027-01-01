use super::Message;
use desktop_assets::assets::{self, Icon};
use desktop_ui_controls::glass::{
    GlassElevation, GlassSurfaceConfig, ResolvedGlassTokens, VisualQualityMode,
    glass_container_style, glass_surface, resolve_glass_tokens,
};
use desktop_ui_controls::system_settings_common::white_label_button_background;
use iced::widget::svg::{self, Svg};
use iced::widget::tooltip::{Position as TooltipPosition, Tooltip};
use iced::widget::{Space, button, container, opaque, row, text};
use iced::{Color, Element, Length, Padding, Theme};

pub fn color_with_alpha(color: Color, alpha: f32) -> Color {
    Color { a: alpha, ..color }
}

pub(crate) fn default_glass_tokens(theme: &Theme) -> ResolvedGlassTokens {
    resolve_glass_tokens(theme, None, VisualQualityMode::Balanced, false, false)
}

fn glass_pill_color(theme: &Theme, dark_alpha: f32, light_alpha: f32) -> Color {
    if theme.extended_palette().is_dark {
        Color::WHITE.scale_alpha(dark_alpha)
    } else {
        Color::from_rgb8(15, 23, 42).scale_alpha(light_alpha)
    }
}

pub fn icon_svg(icon: Icon) -> Svg<'static> {
    Svg::new(assets::get_icon(icon)).width(Length::Fixed(14.0)).height(Length::Fixed(14.0))
}

pub fn icon_svg_style(theme: &Theme, enabled: bool) -> svg::Style {
    let alpha = if enabled { 1.0 } else { 0.35 };

    svg::Style { color: Some(theme.palette().text.scale_alpha(alpha)) }
}

pub fn icon_svg_interactive_style(
    theme: &Theme,
    status: svg::Status,
    enabled: bool,
    active: bool,
) -> svg::Style {
    let alpha = if !enabled {
        0.35
    } else if active || matches!(status, svg::Status::Hovered) {
        1.0
    } else {
        0.72
    };

    svg::Style { color: Some(theme.palette().text.scale_alpha(alpha)) }
}

pub fn icon_toggle_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
    enabled: bool,
    active: bool,
) -> iced::widget::button::Style {
    let icon_alpha = if !enabled {
        0.35
    } else if active
        || matches!(
            status,
            iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed
        )
    {
        1.0
    } else {
        0.72
    };
    let background = if !enabled {
        None
    } else {
        match status {
            iced::widget::button::Status::Hovered => {
                Some(glass_pill_color(theme, 0.10, 0.08).into())
            }
            iced::widget::button::Status::Pressed => {
                Some(glass_pill_color(theme, 0.12, 0.10).into())
            }
            _ if active => Some(glass_pill_color(theme, 0.09, 0.07).into()),
            _ => None,
        }
    };

    iced::widget::button::Style {
        background,
        border: iced::Border { width: 0.0, color: Color::TRANSPARENT, radius: 6.0.into() },
        text_color: theme.palette().text.scale_alpha(icon_alpha),
        ..Default::default()
    }
}

pub fn icon_tooltip_glass_style(tokens: &ResolvedGlassTokens) -> iced::widget::container::Style {
    glass_container_style(tokens, GlassElevation::Elevated, tokens.radius_sm.max(8.0))
}

pub fn icon_tooltip_style(theme: &Theme) -> iced::widget::container::Style {
    let tokens = default_glass_tokens(theme);
    let mut style = icon_tooltip_glass_style(&tokens);
    style.text_color = Some(theme.extended_palette().background.base.text);
    style
}

pub fn icon_button<'a, M: Clone + 'static>(
    icon: Icon,
    tip: &'a str,
    position: TooltipPosition,
    on: M,
) -> Element<'a, M> {
    icon_toggle_button(icon, tip, position, false, on)
}

pub fn icon_toggle_button<'a, M: Clone + 'static>(
    icon: Icon,
    tip: &'a str,
    position: TooltipPosition,
    active: bool,
    on: M,
) -> Element<'a, M> {
    icon_toggle_button_opt(icon, tip, position, active, Some(on))
}

pub fn icon_toggle_button_opt<'a, M: Clone + 'static>(
    icon: Icon,
    tip: &'a str,
    position: TooltipPosition,
    active: bool,
    on: Option<M>,
) -> Element<'a, M> {
    let enabled = on.is_some();

    let btn = button(icon_svg(icon).style(move |theme: &Theme, status| {
        icon_svg_interactive_style(theme, status, enabled, active)
    }))
    .height(Length::Fixed(24.0))
    .padding([4, 6])
    .style(move |theme: &Theme, status| icon_toggle_button_style(theme, status, enabled, active));

    let btn = if let Some(on) = on { btn.on_press(on) } else { btn };
    let tip_content = container(text(tip.to_string())).padding([6, 10]).style(icon_tooltip_style);

    Tooltip::new(btn, tip_content, position).gap(10).into()
}

pub fn menu_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
    is_active: bool,
) -> iced::widget::button::Style {
    let (background, text_alpha) = match status {
        iced::widget::button::Status::Hovered => (glass_pill_color(theme, 0.10, 0.08), 1.0),
        iced::widget::button::Status::Pressed => (glass_pill_color(theme, 0.12, 0.10), 1.0),
        _ if is_active => (glass_pill_color(theme, 0.09, 0.07), 1.0),
        _ => (Color::TRANSPARENT, 0.72),
    };

    iced::widget::button::Style {
        background: Some(iced::Background::Color(background)),
        text_color: theme.palette().text.scale_alpha(text_alpha),
        border: iced::Border {
            width: 0.0,
            color: Color::TRANSPARENT,
            radius: 6.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn workspace_mode_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
    open: bool,
) -> iced::widget::button::Style {
    let (background, text_alpha) = match status {
        iced::widget::button::Status::Hovered => (glass_pill_color(theme, 0.10, 0.08), 1.0),
        iced::widget::button::Status::Pressed => (glass_pill_color(theme, 0.12, 0.10), 1.0),
        _ if open => (glass_pill_color(theme, 0.09, 0.07), 1.0),
        _ => (Color::TRANSPARENT, 0.72),
    };

    iced::widget::button::Style {
        background: Some(background.into()),
        text_color: theme.palette().text.scale_alpha(text_alpha),
        border: iced::Border { width: 0.0, color: Color::TRANSPARENT, radius: 7.0.into() },
        ..Default::default()
    }
}

pub fn menu_container_glass_style(tokens: &ResolvedGlassTokens) -> iced::widget::container::Style {
    glass_container_style(tokens, GlassElevation::Elevated, tokens.radius_md.max(10.0))
}

pub fn menu_container_style(theme: &Theme) -> iced::widget::container::Style {
    menu_container_glass_style(&default_glass_tokens(theme))
}

pub fn menu_container<'a, M: Clone + 'static>(content: Element<'a, M>) -> Element<'a, M> {
    container(content).padding(4).width(Length::Fixed(220.0)).style(menu_container_style).into()
}

pub fn menu_container_with_glass<'a, M: Clone + 'static>(
    content: Element<'a, M>,
    tokens: &ResolvedGlassTokens,
) -> Element<'a, M> {
    let config = GlassSurfaceConfig {
        elevation: GlassElevation::Elevated,
        radius: tokens.radius_md.max(10.0),
        show_top_specular: true,
        padding: Padding::from(4),
        ..Default::default()
    };
    let surface = glass_surface(container(content).width(Length::Fill).into(), tokens, config);
    opaque(container(surface).width(Length::Fixed(220.0)))
}

pub fn menu_item_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
    enabled: bool,
) -> iced::widget::button::Style {
    let background = if !enabled {
        None
    } else if status == iced::widget::button::Status::Hovered {
        Some(white_label_button_background(theme.palette().primary))
    } else {
        None
    };

    iced::widget::button::Style {
        background: background.map(iced::Background::Color),
        text_color: if enabled && status == iced::widget::button::Status::Hovered {
            Color::WHITE
        } else if enabled {
            theme.palette().text
        } else {
            theme.palette().text.scale_alpha(0.35)
        },
        border: iced::Border { width: 0.0, color: Color::TRANSPARENT, radius: 5.0.into() },
        ..Default::default()
    }
}

pub fn menu_item_btn_with_action<'a, M: Clone + 'static>(
    label: &'a str,
    shortcut: Option<&'a str>,
    msg: Option<M>,
    wrap: fn(M) -> M,
) -> Element<'a, M> {
    let enabled = msg.is_some();
    let shortcut_el: Element<'a, M> =
        if let Some(s) = shortcut { text(s).size(12).into() } else { Space::new().into() };
    let content = row![text(label).size(13), Space::new().width(Length::Fill), shortcut_el]
        .width(Length::Fill)
        .align_y(iced::alignment::Vertical::Center);

    let base = button(content)
        .style(move |theme: &Theme, status| menu_item_button_style(theme, status, enabled))
        .width(Length::Fill)
        .padding([4, 12]);

    if let Some(msg) = msg { base.on_press(wrap(msg)).into() } else { base.into() }
}

pub fn menu_separator_glass_style(tokens: &ResolvedGlassTokens) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(iced::Background::Color(tokens.hairline)),
        ..Default::default()
    }
}

pub fn menu_separator_style(theme: &Theme) -> iced::widget::container::Style {
    menu_separator_glass_style(&default_glass_tokens(theme))
}

pub fn menu_separator<'a, M: Clone + 'static>() -> Element<'a, M> {
    container(
        container(Space::new().width(Length::Fill).height(Length::Fixed(1.0)))
            .style(menu_separator_style),
    )
    .padding([4, 12])
    .into()
}

pub fn menu_item_icon_btn_with_action<'a, M: Clone + 'static>(
    icon: Element<'a, M>,
    label: &'a str,
    shortcut: Option<&'a str>,
    msg: Option<M>,
    wrap: fn(M) -> M,
) -> Element<'a, M> {
    let enabled = msg.is_some();
    let icon_el: Element<'a, M> = container(icon)
        .width(Length::Fixed(18.0))
        .height(Length::Fixed(18.0))
        .align_y(iced::alignment::Vertical::Center)
        .into();
    let shortcut_el: Element<'a, M> =
        if let Some(s) = shortcut { text(s).size(12).into() } else { Space::new().into() };
    let content = row![
        icon_el,
        Space::new().width(Length::Fixed(6.0)),
        text(label).size(13),
        Space::new().width(Length::Fill),
        shortcut_el,
    ]
    .width(Length::Fill)
    .align_y(iced::alignment::Vertical::Center);

    let base = button(content)
        .style(move |theme: &Theme, status| menu_item_button_style(theme, status, enabled))
        .width(Length::Fill)
        .padding([6, 12]);

    if let Some(msg) = msg { base.on_press(wrap(msg)).into() } else { base.into() }
}

pub fn menu_item_btn<'a>(
    label: &'a str,
    shortcut: Option<&'a str>,
    msg: Option<Message>,
) -> Element<'a, Message> {
    menu_item_btn_with_action(label, shortcut, msg, |msg| Message::MenuAction(Box::new(msg)))
}
pub fn menu_item_icon_btn<'a>(
    icon: Element<'a, Message>,
    label: &'a str,
    shortcut: Option<&'a str>,
    msg: Option<Message>,
) -> Element<'a, Message> {
    menu_item_icon_btn_with_action(icon, label, shortcut, msg, |msg| {
        Message::MenuAction(Box::new(msg))
    })
}

pub fn menu_btn_with_actions<'a, M: Clone + 'static>(
    label: &'a str,
    is_active: bool,
    on_press: M,
    on_enter: impl Into<Option<M>>,
) -> Element<'a, M> {
    let btn = button(
        text(label).size(13).height(Length::Fill).align_y(iced::alignment::Vertical::Center),
    )
    .on_press(on_press)
    .height(Length::Fill)
    .style(move |theme: &Theme, status| menu_button_style(theme, status, is_active))
    .padding([0, 10]);
    let area = iced::widget::mouse_area(btn);
    if let Some(on_enter) = on_enter.into() { area.on_enter(on_enter).into() } else { area.into() }
}

use super::*;

pub(super) fn resolve_tokens(
    tokens: Option<&ResolvedGlassTokens>,
    theme: &Theme,
) -> ResolvedGlassTokens {
    tokens.cloned().unwrap_or_else(|| default_glass_tokens(theme))
}

pub fn sidebar_style_with_tokens(tokens: &ResolvedGlassTokens) -> container::Style {
    container::Style {
        text_color: Some(tokens.text_primary),
        background: Some(Background::Color(tokens.sidebar_bg)),
        border: Border { color: tokens.hairline, width: 1.0, radius: 0.0.into() },
        shadow: Shadow::default(),
        snap: false,
    }
}

pub fn sidebar_style(theme: &Theme) -> container::Style {
    sidebar_style_with_tokens(&default_glass_tokens(theme))
}

pub fn navigation_button_style_with_tokens(
    tokens: &ResolvedGlassTokens,
    status: button::Status,
) -> button::Style {
    let (background, text_color) = match status {
        button::Status::Pressed => (Some(tokens.sidebar_active_pill), tokens.text_primary),
        button::Status::Hovered => (Some(tokens.sidebar_hover_pill), tokens.text_primary),
        _ => (None, tokens.text_secondary),
    };
    let radius = tokens.radius_md.clamp(8.0, 10.0);
    button::Style {
        background: background.map(Background::Color),
        text_color,
        border: Border { color: Color::TRANSPARENT, width: 0.0, radius: radius.into() },
        ..Default::default()
    }
}

pub(super) fn navigation_button_style(theme: &Theme, status: button::Status) -> button::Style {
    navigation_button_style_with_tokens(&default_glass_tokens(theme), status)
}

pub fn navigation_selection_style_with_tokens(
    tokens: &ResolvedGlassTokens,
    status: button::Status,
    selected: bool,
) -> button::Style {
    if selected {
        let radius = tokens.radius_md.clamp(8.0, 10.0);
        return button::Style {
            background: Some(Background::Color(tokens.sidebar_active_pill)),
            text_color: tokens.text_primary,
            border: Border { color: Color::TRANSPARENT, width: 0.0, radius: radius.into() },
            ..Default::default()
        };
    }
    navigation_button_style_with_tokens(tokens, status)
}

pub(super) fn navigation_selection_style(
    theme: &Theme,
    status: button::Status,
    selected: bool,
) -> button::Style {
    navigation_selection_style_with_tokens(&default_glass_tokens(theme), status, selected)
}

pub(super) fn header_icon_with_tokens(
    icon: Icon,
    tokens: Option<&ResolvedGlassTokens>,
) -> svg::Svg<'static> {
    let owned = tokens.cloned();
    svg::Svg::new(assets::get_icon(icon))
        .width(Length::Fixed(WORK_HEADER_ICON_SIZE))
        .height(Length::Fixed(WORK_HEADER_ICON_SIZE))
        .style(move |theme: &Theme, _status| {
            let resolved = resolve_tokens(owned.as_ref(), theme);
            svg::Style { color: Some(resolved.text_secondary) }
        })
}

pub fn header_control_style_with_tokens(
    tokens: &ResolvedGlassTokens,
    active: bool,
    status: button::Status,
) -> button::Style {
    let (background, text_color) = if active || status == button::Status::Pressed {
        (Some(tokens.sidebar_active_pill), tokens.text_primary)
    } else if status == button::Status::Hovered {
        (Some(tokens.sidebar_hover_pill), tokens.text_primary)
    } else {
        (None, tokens.text_secondary)
    };
    let radius = tokens.radius_md.clamp(8.0, 10.0);
    button::Style {
        background: background.map(Background::Color),
        text_color,
        border: Border { color: Color::TRANSPARENT, width: 0.0, radius: radius.into() },
        ..Default::default()
    }
}

pub(super) fn header_control_style(
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + Copy {
    move |theme, status| {
        header_control_style_with_tokens(&default_glass_tokens(theme), active, status)
    }
}

pub(super) fn header_icon_button_with_tokens(
    i18n: desktop_i18n::I18n,
    icon: Icon,
    label: &'static str,
    message: Message,
    active: bool,
    tooltip_position: TooltipPosition,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    header_icon_button_with_tooltip_tokens(
        i18n,
        header_icon_with_tokens(icon, tokens),
        label,
        message,
        active,
        WORK_HEADER_CONTROL_SIZE,
        tooltip_position,
        tokens,
    )
}

pub(super) fn header_icon_button_sized_with_tokens(
    i18n: desktop_i18n::I18n,
    icon: svg::Svg<'static>,
    label: &'static str,
    message: Message,
    active: bool,
    control_size: f32,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    header_icon_button_with_tooltip_tokens(
        i18n,
        icon,
        label,
        message,
        active,
        control_size,
        TooltipPosition::Bottom,
        tokens,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn header_icon_button_with_tooltip_tokens(
    i18n: desktop_i18n::I18n,
    icon: svg::Svg<'static>,
    label: &'static str,
    message: Message,
    active: bool,
    control_size: f32,
    tooltip_position: TooltipPosition,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let control = icon_control_with_tokens(icon, Some(message), active, control_size, tokens);
    let gap = match tooltip_position {
        TooltipPosition::Right => 8,
        _ => 6,
    };
    let tooltip_tokens = tokens.cloned();
    Tooltip::new(
        control,
        container(text(i18n.__(label)).size(12)).padding([6, 8]).style(move |theme: &Theme| {
            if let Some(tokens) = tooltip_tokens.as_ref() {
                tooltip_glass_style(tokens)
            } else {
                tooltip_style(theme)
            }
        }),
        tooltip_position,
    )
    .gap(gap)
    .into()
}

pub(super) fn icon_control_with_tokens(
    icon: svg::Svg<'static>,
    message: Option<Message>,
    active: bool,
    control_size: f32,
    tokens: Option<&ResolvedGlassTokens>,
) -> button::Button<'static, Message> {
    let owned = tokens.cloned();
    let mut control = button(
        container(icon)
            .width(Length::Fixed(control_size))
            .height(Length::Fixed(control_size))
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center),
    )
    .padding(0)
    .style(move |theme, status| {
        if let Some(tokens) = owned.as_ref() {
            header_control_style_with_tokens(tokens, active, status)
        } else {
            header_control_style(active)(theme, status)
        }
    });
    if let Some(message) = message {
        control = control.on_press(message);
    }

    control
}

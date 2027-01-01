use iced::widget::column;

use super::*;

pub(super) fn navigation_icon_with_tokens(
    icon: Icon,
    tokens: Option<&ResolvedGlassTokens>,
) -> svg::Svg<'static> {
    navigation_icon_enabled_with_tokens(icon, true, tokens)
}

pub(super) fn navigation_icon_enabled_with_tokens(
    icon: Icon,
    enabled: bool,
    tokens: Option<&ResolvedGlassTokens>,
) -> svg::Svg<'static> {
    let size = match icon {
        Icon::Plus | Icon::Grid1x2 => 15.0,
        _ => 18.0,
    };
    let owned = tokens.cloned();
    svg::Svg::new(assets::get_icon(icon))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(move |theme: &Theme, _status| {
            let resolved = resolve_tokens(owned.as_ref(), theme);
            let color = if enabled { resolved.text_secondary } else { resolved.text_subtle };
            svg::Style { color: Some(color) }
        })
}

pub(super) fn navigation_button_with_tokens(
    i18n: desktop_i18n::I18n,
    label: &'static str,
    icon: Icon,
    message: Message,
    trailing: Option<&'static str>,
    selected: bool,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    navigation_button_maybe_with_tokens(
        i18n,
        label,
        icon,
        Some(message),
        trailing,
        selected,
        tokens,
    )
}

pub(super) fn navigation_button_maybe_with_tokens(
    i18n: desktop_i18n::I18n,
    label: &'static str,
    icon: Icon,
    message: Option<Message>,
    trailing: Option<&'static str>,
    selected: bool,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let enabled = message.is_some();
    let label_tokens = tokens.cloned();
    let mut content = row![
        container(navigation_icon_enabled_with_tokens(icon, enabled, tokens))
            .width(Length::Fixed(WORK_NAVIGATION_ICON_COLUMN_WIDTH)),
        text(i18n.__(label)).size(14).style(move |theme: &Theme| {
            let color =
                (!enabled).then(|| resolve_tokens(label_tokens.as_ref(), theme).text_subtle);
            text::Style { color }
        }),
        Space::new().width(Length::Fill),
    ]
    .spacing(10)
    .align_y(iced::Alignment::Center)
    .width(Length::Fill);

    if let Some(trailing) = trailing {
        let trailing_tokens = tokens.cloned();
        content = content.push(text(i18n.__(trailing)).size(11).style(move |theme: &Theme| {
            text::Style { color: Some(resolve_tokens(trailing_tokens.as_ref(), theme).text_subtle) }
        }));
    }

    let button_tokens = tokens.cloned();
    let mut control =
        button(content).padding([9, 11]).width(Length::Fill).style(move |theme, status| {
            if let Some(tokens) = button_tokens.as_ref() {
                navigation_selection_style_with_tokens(tokens, status, selected)
            } else {
                navigation_selection_style(theme, status, selected)
            }
        });
    if let Some(message) = message {
        control = control.on_press(message);
    }
    control.into()
}

pub(super) fn more_menu_style_with_tokens(tokens: &ResolvedGlassTokens) -> container::Style {
    glass_container_style(tokens, GlassElevation::Elevated, tokens.radius_lg)
}

pub(super) fn more_menu_style(theme: &Theme) -> container::Style {
    more_menu_style_with_tokens(&default_glass_tokens(theme))
}

pub(super) fn more_menu_divider_with_tokens(
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let owned = tokens.cloned();
    container(Space::new().height(Length::Fixed(1.0)))
        .width(Length::Fill)
        .style(move |theme: &Theme| container::Style {
            background: Some(Background::Color(resolve_tokens(owned.as_ref(), theme).hairline)),
            ..Default::default()
        })
        .into()
}

pub(super) fn close_more_then(message: Message) -> Message {
    Message::Batch(vec![Message::View(ViewMessage::WorkSidebarMoreClosed), message])
}

pub(super) fn more_menu_action_with_tokens(
    i18n: desktop_i18n::I18n,
    label: &'static str,
    icon: Icon,
    message: Message,
    width: Length,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let owned = tokens.cloned();
    button(
        row![
            container(navigation_icon_with_tokens(icon, tokens)).width(Length::Fixed(28.0)),
            text(i18n.__(label)).size(15),
        ]
        .spacing(10)
        .align_y(iced::Alignment::Center),
    )
    .on_press(close_more_then(message))
    .padding([11, 12])
    .width(width)
    .style(move |theme, status| {
        if let Some(tokens) = owned.as_ref() {
            navigation_button_style_with_tokens(tokens, status)
        } else {
            navigation_button_style(theme, status)
        }
    })
    .into()
}

pub(super) fn more_menu_items_with_tokens(
    i18n: desktop_i18n::I18n,
    width: Length,
    tokens: Option<&ResolvedGlassTokens>,
) -> iced::widget::Column<'static, Message> {
    let specs = more_menu_item_specs();
    let add_url = Message::Batch(vec![
        Message::View(ViewMessage::OpenApps),
        Message::View(ViewMessage::ToggleWebLinksMenu),
    ]);
    let items = column![
        more_menu_action_with_tokens(i18n, specs[0].0, specs[0].1, add_url, width, tokens),
        more_menu_divider_with_tokens(tokens),
        more_menu_action_with_tokens(
            i18n,
            specs[1].0,
            specs[1].1,
            Message::View(ViewMessage::OpenKnowledge),
            width,
            tokens,
        ),
        more_menu_action_with_tokens(
            i18n,
            specs[2].0,
            specs[2].1,
            Message::View(ViewMessage::OpenWorkflowTool),
            width,
            tokens,
        ),
        more_menu_divider_with_tokens(tokens),
        more_menu_action_with_tokens(
            i18n,
            specs[3].0,
            specs[3].1,
            Message::View(ViewMessage::OpenApps),
            width,
            tokens,
        ),
    ]
    .spacing(3)
    .width(width);

    #[cfg(not(target_arch = "wasm32"))]
    let items = if desktop_ui_controls::shiju_cloud_enabled() {
        let messages = [
            Message::DigitalEmployees,
            Message::ShijuApps(ShijuAppsMessage::Open),
            Message::SkillHub(SkillHubMessage::OpenShijuSkills),
            expert_hub_message(ExpertHubSection::Knowledge),
        ];
        items.push(more_menu_divider_with_tokens(tokens)).extend(
            specs[4..].iter().zip(messages).map(|(&(label, icon), message)| {
                more_menu_action_with_tokens(i18n, label, icon, message, width, tokens)
            }),
        )
    } else {
        items
    };
    items
}

pub(super) fn more_control_with_tokens(
    app: &ViewInput<'_>,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let (label, icon, trailing) = navigation_specs()[5];
    let i18n = desktop_i18n::I18n::new(app.desktop_locale);
    let trigger = navigation_button_with_tokens(
        i18n,
        label,
        icon,
        Message::View(ViewMessage::WorkSidebarMoreOpened),
        trailing,
        app.work_sidebar_more_open
            || matches!(
                app.navigation_page,
                Some(
                    NavigationPage::DigitalEmployees
                        | NavigationPage::ShijuApps
                        | NavigationPage::ShijuSkills
                        | NavigationPage::Knowledge
                )
            ),
        tokens,
    );
    let hover_trigger =
        mouse_area(trigger).on_enter(Message::View(ViewMessage::WorkSidebarMoreOpened));
    let menu_tokens = tokens.cloned();
    let items = more_menu_items_with_tokens(i18n, Length::Fill, tokens);
    let scroll = scrollable(items).direction(Direction::Vertical(
        Scrollbar::new()
            .width(WORK_SIDEBAR_SCROLLBAR_WIDTH)
            .scroller_width(WORK_SIDEBAR_SCROLLBAR_WIDTH)
            .margin(3),
    ));
    let menu = container(scroll)
        .padding([12, 14])
        .width(Length::Fixed(252.0))
        .style(move |theme| {
            if let Some(tokens) = menu_tokens.as_ref() {
                more_menu_style_with_tokens(tokens)
            } else {
                more_menu_style(theme)
            }
        });
    SideOverlay::new(hover_trigger, menu)
        .show(app.work_sidebar_more_open)
        .gap(8.0)
        .on_close(Message::View(ViewMessage::WorkSidebarMoreClosed))
        .on_mouse_exit(Message::View(ViewMessage::WorkSidebarMoreClosed))
        .into()
}

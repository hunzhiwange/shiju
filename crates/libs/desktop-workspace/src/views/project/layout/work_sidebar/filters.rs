use iced::widget::column;

use super::*;

pub(super) fn filter_active(app: &ViewInput<'_>) -> bool {
    app.work_sidebar_filter_scope != WorkSidebarFilterScope::All
        || app.work_sidebar_filter_status != WorkSidebarFilterStatus::All
        || app.work_sidebar_filter_time != WorkSidebarFilterTime::All
}

pub(super) fn filter_option_style_with_tokens(
    tokens: &ResolvedGlassTokens,
    selected: bool,
    status: button::Status,
) -> button::Style {
    let (background, text_color) = if selected || status == button::Status::Pressed {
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

pub(super) fn filter_option_with_tokens(
    i18n: desktop_i18n::I18n,
    label: &'static str,
    selected: bool,
    message: Message,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let mut content = row![text(i18n.__(label)).size(14), Space::new().width(Length::Fill)]
        .align_y(iced::Alignment::Center);
    if selected {
        content = content.push(
            header_icon_with_tokens(Icon::Check, tokens)
                .width(Length::Fixed(15.0))
                .height(Length::Fixed(15.0)),
        );
    }
    let owned = tokens.cloned();
    button(content)
        .on_press(message)
        .padding([9, 11])
        .width(Length::Fill)
        .style(move |theme, status| {
            let resolved = resolve_tokens(owned.as_ref(), theme);
            filter_option_style_with_tokens(&resolved, selected, status)
        })
        .into()
}

pub(super) fn filter_divider_with_tokens(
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

pub(super) fn filter_popover_style_with_tokens(tokens: &ResolvedGlassTokens) -> container::Style {
    glass_container_style(tokens, GlassElevation::Elevated, tokens.radius_lg)
}

fn filter_section_label(
    label: &'static str,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let owned = tokens.cloned();
    text(label)
        .size(11)
        .style(move |theme: &Theme| text::Style {
            color: Some(resolve_tokens(owned.as_ref(), theme).text_subtle),
        })
        .into()
}

pub(super) fn filter_popover_with_tokens(
    app: &ViewInput<'_>,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let i18n = desktop_i18n::I18n::new(app.desktop_locale);
    let scope = app.work_sidebar_filter_scope;
    let status = app.work_sidebar_filter_status;
    let time = app.work_sidebar_filter_time;
    let content = column![
        filter_section_label(i18n.__("筛选状态"), tokens),
        filter_option_with_tokens(
            i18n,
            i18n.__("全部状态"),
            status == WorkSidebarFilterStatus::All,
            Message::View(ViewMessage::WorkSidebarFilterStatusSelected(
                WorkSidebarFilterStatus::All,
            )),
            tokens,
        ),
        filter_option_with_tokens(
            i18n,
            i18n.__("需要确认"),
            status == WorkSidebarFilterStatus::NeedsConfirmation,
            Message::View(ViewMessage::WorkSidebarFilterStatusSelected(
                WorkSidebarFilterStatus::NeedsConfirmation,
            )),
            tokens,
        ),
        filter_option_with_tokens(
            i18n,
            i18n.__("进行中"),
            status == WorkSidebarFilterStatus::InProgress,
            Message::View(ViewMessage::WorkSidebarFilterStatusSelected(
                WorkSidebarFilterStatus::InProgress,
            )),
            tokens,
        ),
        filter_option_with_tokens(
            i18n,
            i18n.__("已完成"),
            status == WorkSidebarFilterStatus::Completed,
            Message::View(ViewMessage::WorkSidebarFilterStatusSelected(
                WorkSidebarFilterStatus::Completed,
            )),
            tokens,
        ),
        filter_option_with_tokens(
            i18n,
            i18n.__("待处理"),
            status == WorkSidebarFilterStatus::Pending,
            Message::View(ViewMessage::WorkSidebarFilterStatusSelected(
                WorkSidebarFilterStatus::Pending,
            )),
            tokens,
        ),
        filter_divider_with_tokens(tokens),
        filter_section_label(i18n.__("筛选范围"), tokens),
        filter_option_with_tokens(
            i18n,
            i18n.__("全部项目"),
            scope == WorkSidebarFilterScope::All,
            Message::View(ViewMessage::WorkSidebarFilterScopeSelected(WorkSidebarFilterScope::All)),
            tokens,
        ),
        filter_option_with_tokens(
            i18n,
            i18n.__("当前项目"),
            scope == WorkSidebarFilterScope::CurrentProject,
            Message::View(ViewMessage::WorkSidebarFilterScopeSelected(
                WorkSidebarFilterScope::CurrentProject,
            )),
            tokens,
        ),
        filter_divider_with_tokens(tokens),
        filter_section_label(i18n.__("筛选时间"), tokens),
        filter_option_with_tokens(
            i18n,
            i18n.__("全部时间"),
            time == WorkSidebarFilterTime::All,
            Message::View(ViewMessage::WorkSidebarFilterTimeSelected(WorkSidebarFilterTime::All)),
            tokens,
        ),
        filter_option_with_tokens(
            i18n,
            i18n.__("最近 24 小时"),
            time == WorkSidebarFilterTime::LastDay,
            Message::View(ViewMessage::WorkSidebarFilterTimeSelected(
                WorkSidebarFilterTime::LastDay,
            )),
            tokens,
        ),
        filter_option_with_tokens(
            i18n,
            i18n.__("最近 7 天"),
            time == WorkSidebarFilterTime::LastSevenDays,
            Message::View(ViewMessage::WorkSidebarFilterTimeSelected(
                WorkSidebarFilterTime::LastSevenDays,
            )),
            tokens,
        ),
        filter_option_with_tokens(
            i18n,
            i18n.__("最近 30 天"),
            time == WorkSidebarFilterTime::LastThirtyDays,
            Message::View(ViewMessage::WorkSidebarFilterTimeSelected(
                WorkSidebarFilterTime::LastThirtyDays,
            )),
            tokens,
        ),
        filter_divider_with_tokens(tokens),
        filter_option_with_tokens(
            i18n,
            i18n.__("重置筛选条件"),
            false,
            Message::View(ViewMessage::WorkSidebarFilterReset),
            tokens,
        ),
    ]
    .spacing(4);

    let popover_tokens = tokens.cloned();
    container(content)
        .padding([12, 14])
        .width(Length::Fixed(264.0))
        .style(move |theme| {
            let resolved = resolve_tokens(popover_tokens.as_ref(), theme);
            filter_popover_style_with_tokens(&resolved)
        })
        .into()
}

pub(super) fn filter_control_with_tokens(
    app: &ViewInput<'_>,
    tooltip_position: TooltipPosition,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let (icon, label) = header_icon_specs(app.work_sidebar_collapsed)[4];
    let trigger = header_icon_button_with_tooltip_tokens(
        desktop_i18n::I18n::new(app.desktop_locale),
        header_icon_with_tokens(icon, tokens),
        label,
        Message::View(ViewMessage::WorkSidebarFilterToggled),
        app.work_sidebar_filter_open || filter_active(app),
        WORK_FILTER_CONTROL_SIZE,
        tooltip_position,
        tokens,
    );
    BelowOverlay::new(trigger, filter_popover_with_tokens(app, tokens))
        .show(app.work_sidebar_filter_open)
        .gap(6.0)
        .on_close(Message::View(ViewMessage::WorkSidebarFilterClosed))
        .into()
}

pub(super) fn search_control_with_tokens(
    i18n: desktop_i18n::I18n,
    tooltip_position: TooltipPosition,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let (icon, label) = header_icon_specs(false)[3];
    header_icon_button_with_tokens(
        i18n,
        icon,
        label,
        Message::Batch(vec![
            Message::View(ViewMessage::WorkSidebarFilterClosed),
            Message::View(ViewMessage::WorkSidebarMoreClosed),
            Message::Search(SearchMessage::Open),
        ]),
        false,
        tooltip_position,
        tokens,
    )
}

pub(super) fn sidebar_toggle_control_with_tokens(
    app: &ViewInput<'_>,
    tooltip_position: TooltipPosition,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let (icon, label) = header_icon_specs(app.work_sidebar_collapsed)[0];
    header_icon_button_with_tokens(
        desktop_i18n::I18n::new(app.desktop_locale),
        icon,
        label,
        Message::View(ViewMessage::WorkSidebarToggled),
        false,
        tooltip_position,
        tokens,
    )
}

pub fn refresh_all_message(app: &ViewInput<'_>) -> Message {
    let mut seen = std::collections::HashSet::new();
    Message::Batch(
        app.recent_projects
            .iter()
            .filter(|path| seen.insert((*path).clone()))
            .cloned()
            .map(|path| Message::Project(ProjectMessage::ProjectLoadSessions(path)))
            .collect(),
    )
}

pub(super) fn refresh_all_control_at_with_tokens(
    app: &ViewInput<'_>,
    tooltip_position: TooltipPosition,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let (icon, label) = header_icon_specs(app.work_sidebar_collapsed)[1];
    let is_refreshing =
        app.recent_projects.iter().any(|path| app.project_sessions_loading.contains(path));
    header_icon_button_with_tokens(
        desktop_i18n::I18n::new(app.desktop_locale),
        icon,
        label,
        refresh_all_message(app),
        is_refreshing,
        tooltip_position,
        tokens,
    )
}

pub fn refresh_all_control(app: &ViewInput<'_>) -> Element<'static, Message> {
    refresh_all_control_at_with_tokens(app, TooltipPosition::Right, None)
}

pub(super) fn task_pool_control_at_with_tokens(
    app: &ViewInput<'_>,
    tooltip_position: TooltipPosition,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let (icon, label) = header_icon_specs(app.work_sidebar_collapsed)[2];
    header_icon_button_with_tokens(
        desktop_i18n::I18n::new(app.desktop_locale),
        icon,
        label,
        Message::TaskBoard(TaskBoardMessage::ToggleBoard),
        false,
        tooltip_position,
        tokens,
    )
}

pub fn task_pool_control(app: &ViewInput<'_>) -> Element<'static, Message> {
    let tooltip_position =
        if app.work_sidebar_collapsed { TooltipPosition::Right } else { TooltipPosition::Bottom };
    task_pool_control_at_with_tokens(app, tooltip_position, None)
}

pub(super) fn expanded_header_with_tokens(
    app: &ViewInput<'_>,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let i18n = desktop_i18n::I18n::new(app.desktop_locale);
    let title_tokens = tokens.cloned();
    row![
        container(text(i18n.__("识矩")).size(17).style(move |theme: &Theme| text::Style {
            color: Some(resolve_tokens(title_tokens.as_ref(), theme).text_primary),
        }))
        .width(Length::Fill)
        .align_y(iced::alignment::Vertical::Center),
        sidebar_toggle_control_with_tokens(app, TooltipPosition::Bottom, tokens),
        task_pool_control_at_with_tokens(app, TooltipPosition::Bottom, tokens),
        search_control_with_tokens(i18n, TooltipPosition::Bottom, tokens),
        filter_control_with_tokens(app, TooltipPosition::Bottom, tokens),
    ]
    .spacing(4)
    .align_y(iced::Alignment::Center)
    .width(Length::Fill)
    .into()
}

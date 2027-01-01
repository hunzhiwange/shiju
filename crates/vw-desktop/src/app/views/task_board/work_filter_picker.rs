use crate::app::components::system_settings_common::{
    icon_svg, primary_action_btn_style, rounded_action_btn_style, settings_muted_text_style,
    settings_segment_button_style, settings_text_input, settings_text_input_style,
};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_task_board::message::AdvancedWorkFilterAction;
use desktop_task_board::task_type;
use desktop_task_board::work_views::{WorkFilterField, WorkPriorityLevel, WorkScopeField};
use desktop_task_model::{DEFAULT_TASK_WORKFLOW_ID, TASK_AGENT_MAIN, TaskStatus, TaskVersionField};
use desktop_ui_controls::glass::{
    GlassElevation, GlassSurfaceConfig, ResolvedGlassTokens, VisualQualityMode,
    glass_container_style, glass_surface, resolve_glass_tokens,
};
use desktop_ui_controls::{
    overlays::SideOverlay, single_line_label::SingleLineLabel,
    system_settings_common::icons::icon_btn_svg_style,
};
use iced::widget::{
    button, column, container, mouse_area, opaque, row, scrollable, text, text_input,
};
use iced::{
    Alignment, Background, Border, Color, Element, Font, Length, Padding, Shadow, Theme, Vector,
};
use std::collections::{BTreeMap, HashMap};

pub(in crate::app) const WORK_FILTER_SEARCH_INPUT_ID: &str = "task-board-filter-search";

pub(in crate::app) fn inherited_filter_query(app: &App, field: &WorkFilterField) -> String {
    let query = app.task_board.work_filter_query.trim();
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let label = field_label(app, i18n, field);
    if field.has_search() && !label.to_lowercase().contains(&query.to_lowercase()) {
        query.to_owned()
    } else {
        String::new()
    }
}

pub(super) fn view(app: &App, narrow: bool) -> Element<'_, Message> {
    let board = &app.task_board;
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let query = board.work_filter_query.trim().to_lowercase();
    let search = row![
        icon_svg(Icon::Search, 15.0).style(super::style::muted_icon),
        settings_text_input(i18n.__("按字段或值筛选…"), &board.work_filter_query)
            .id(WORK_FILTER_SEARCH_INPUT_ID)
            .width(Length::Fill)
            .style(search_input_style)
            .on_input(|value| TaskBoardMessage::SearchWorkFilter(value).into()),
    ]
    .spacing(2)
    .align_y(Alignment::Center);
    let mut footer = row![].spacing(8).align_y(Alignment::Center);
    let advanced_enabled =
        board.work_filter.advanced.as_ref().is_some_and(|group| group.condition_count() > 0);
    if !advanced_enabled {
        footer = footer.push(menu_row(
            Icon::Sliders,
            i18n.__("切换到高级筛选").to_owned(),
            TaskBoardMessage::AdvancedWorkFilter(AdvancedWorkFilterAction::Open),
            false,
        ));
    } else {
        footer = footer.push(iced::widget::Space::new().width(Length::Fill));
    }
    let footer = footer.push(
        button(text(i18n.__("应用筛选")).size(13))
            .padding([6, 12])
            .style(primary_action_btn_style)
            .on_press(TaskBoardMessage::ApplyQuickWorkFilter.into()),
    );
    let tokens = &app.appearance.glass_tokens;
    let content = match &board.work_filter_field {
        Some(field) if narrow => {
            let back = button(
                row![
                    icon_svg(Icon::ChevronLeft, 12.0).style(icon_btn_svg_style),
                    text(i18n.__("返回")).size(12),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .padding([5, 6])
            .style(rounded_action_btn_style)
            .on_press(TaskBoardMessage::DismissWorkFilterField(field.clone()).into());
            let heading = row![back, SingleLineLabel::new(field_label(app, i18n, field), 13.0)]
                .spacing(8)
                .align_y(Alignment::Center);
            column![container(heading).padding([0, 7]), field_controls(app, i18n, field, false),]
        }
        _ => column![
            container(search).padding([0, 12]),
            hairline_divider(tokens),
            scroll_options(field_list(app, i18n, &query, narrow), 350),
        ],
    };
    glass_popover(
        content
            .push(hairline_divider(tokens))
            .push(container(footer).padding([2, 7]))
            .spacing(5)
            .into(),
        tokens,
        304.0,
        Padding::from([6, 0]),
    )
}

pub(super) fn popover_glass_surface(tokens: &ResolvedGlassTokens) -> container::Style {
    glass_container_style(tokens, GlassElevation::Elevated, tokens.radius_lg.clamp(12.0, 16.0))
}

pub(super) fn popover_surface(theme: &Theme) -> container::Style {
    let tokens = resolve_glass_tokens(theme, None, VisualQualityMode::Balanced, false, false);
    popover_glass_surface(&tokens)
}

fn hairline_divider(tokens: &ResolvedGlassTokens) -> Element<'static, Message> {
    let color = tokens.hairline;
    container(iced::widget::Space::new().width(Length::Fill).height(Length::Fixed(1.0)))
        .style(move |_| container::Style {
            background: Some(Background::Color(color)),
            ..Default::default()
        })
        .into()
}

fn glass_popover<'a>(
    body: Element<'a, Message>,
    tokens: &ResolvedGlassTokens,
    width: f32,
    padding: Padding,
) -> Element<'a, Message> {
    let config = GlassSurfaceConfig {
        elevation: GlassElevation::Elevated,
        radius: tokens.radius_lg.clamp(12.0, 16.0),
        show_top_specular: true,
        padding,
        ..Default::default()
    };
    let surface = glass_surface(container(body).width(Length::Fill).into(), tokens, config);
    opaque(container(surface).width(width))
}

fn search_input_style(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let mut style = settings_text_input_style(theme, status);
    if !matches!(status, text_input::Status::Focused { .. }) {
        style.background = Color::TRANSPARENT.into();
        style.border.width = 0.0;
    }
    style
}

pub(super) fn scroll_options<'a>(
    options: Element<'a, Message>,
    height: u32,
) -> Element<'a, Message> {
    container(
        scrollable(container(options).width(Length::Fill).padding([0, 7]))
            .height(Length::Shrink)
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(4).scroller_width(4),
            )),
    )
    .max_height(height)
    .into()
}

fn field_controls<'a>(
    app: &'a App,
    i18n: I18n,
    field: &WorkFilterField,
    show_title: bool,
) -> Element<'a, Message> {
    let query = &app.task_board.work_filter_value_query;
    let mut header = column![].spacing(5);
    let operator = match field {
        WorkFilterField::TaskType => Some(task_type_operator(app, i18n)),
        WorkFilterField::Status => Some(status_operator(app, i18n)),
        WorkFilterField::Priority => Some(priority_operator(app, i18n)),
        WorkFilterField::Scope(scope) => Some(scope_operator(app, i18n, *scope)),
        WorkFilterField::Label => Some(label_operator(app, i18n)),
        WorkFilterField::Module => Some(module_operator(app, i18n)),
        _ => field.version_field().map(|version| release_operator(app, i18n, version)),
    };
    if let Some(operator) = operator {
        header = header.push(operator);
    } else if show_title {
        header = header.push(
            text(field_label(app, i18n, field))
                .size(13)
                .font(Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT }),
        );
    }
    if field.has_search() {
        header = header.push(
            settings_text_input(i18n.__("搜索筛选值…"), query)
                .on_input(|value| TaskBoardMessage::SearchWorkFilterValue(value).into()),
        );
    }
    let height = if matches!(field, WorkFilterField::Date) { 348 } else { 264 };
    let choices = field_options(app, i18n, field, &query.trim().to_lowercase());
    column![
        container(header).padding([0, 7]),
        hairline_divider(&app.appearance.glass_tokens),
        scroll_options(choices, height),
    ]
    .spacing(5)
    .into()
}

pub(super) fn field_label(app: &App, i18n: I18n, field: &WorkFilterField) -> String {
    match field {
        WorkFilterField::TaskType => i18n.__("任务类型"),
        WorkFilterField::Status => i18n.__("状态"),
        WorkFilterField::AgentRunning => i18n.__("智能体状态"),
        WorkFilterField::ReadState => i18n.__("阅读状态"),
        WorkFilterField::Agent => i18n.__("执行智能体"),
        WorkFilterField::Priority => i18n.__("优先级"),
        WorkFilterField::Date => i18n.__("日期"),
        WorkFilterField::Scope(scope) => i18n.__(scope.label()),
        WorkFilterField::Label => i18n.__("标签"),
        WorkFilterField::AffectedVersion => i18n.__("影响版本"),
        WorkFilterField::Release => i18n.__("发布"),
        WorkFilterField::Module => i18n.__("模块"),
        WorkFilterField::Advanced => i18n.__("高级筛选"),
        WorkFilterField::Property(id) => app
            .task_board
            .task_properties
            .iter()
            .find(|property| &property.id == id)
            .map_or(i18n.__("属性已不存在"), |property| property.name.as_str()),
    }
    .to_owned()
}

pub(super) fn fields(app: &App) -> Vec<(WorkFilterField, Icon)> {
    let board = &app.task_board;
    let builtins = [
        (WorkFilterField::TaskType, Icon::ListTask),
        (WorkFilterField::Status, Icon::Circle),
        (WorkFilterField::AgentRunning, Icon::Robot),
        (WorkFilterField::ReadState, Icon::Eye),
        (WorkFilterField::Priority, Icon::BarChartFill),
        (WorkFilterField::Date, Icon::Calendar),
    ];
    let scopes = [
        WorkScopeField::Assignee,
        WorkScopeField::Creator,
        WorkScopeField::Relation,
        WorkScopeField::Project,
    ]
    .map(|field| (WorkFilterField::Scope(field), super::work_filter_scope::field_icon(field)));
    let other = [
        (WorkFilterField::Scope(WorkScopeField::ProjectStatus), Icon::Circle),
        (WorkFilterField::Scope(WorkScopeField::Resolution), Icon::CheckCircle),
        (WorkFilterField::Scope(WorkScopeField::Archive), Icon::Box),
        (WorkFilterField::Label, Icon::ListUl),
        (WorkFilterField::AffectedVersion, Icon::Box),
        (WorkFilterField::Release, Icon::Box),
        (WorkFilterField::Module, Icon::Grid1x2),
        (WorkFilterField::Scope(WorkScopeField::DueDate), Icon::Calendar),
        (WorkFilterField::Agent, Icon::Robot),
    ];
    let properties = board
        .task_properties
        .iter()
        .filter(|property| {
            !property.archived
                || board.work_property_values.contains_key(&property.id)
                || board.work_unset_properties.contains(&property.id)
        })
        .map(|property| (WorkFilterField::Property(property.id.clone()), Icon::Sliders));
    builtins.into_iter().chain(scopes).chain(other).chain(properties).collect()
}

pub(super) fn filter_fields(app: &App) -> Vec<(WorkFilterField, Icon)> {
    let mut fields = fields(app);
    let filter = &app.task_board.work_filter;
    for id in filter.properties.keys().chain(filter.unset_properties.iter()) {
        let field = WorkFilterField::Property(id.clone());
        if !fields.iter().any(|(existing, _)| existing == &field) {
            fields.push((field, Icon::Sliders));
        }
    }
    fields.push((WorkFilterField::Advanced, Icon::Sliders));
    fields
}

fn field_list<'a>(app: &'a App, i18n: I18n, query: &str, narrow: bool) -> Element<'a, Message> {
    use super::work_filter_bar::value_summary;

    let board = &app.task_board;
    let draft = crate::app::message::task_board::work_filter_draft(app).ok();
    let mut enabled = Vec::new();
    let mut available = Vec::new();
    let mut properties = Vec::new();
    for (field, icon) in filter_fields(app) {
        let label = field_label(app, i18n, &field);
        let applied = value_summary(app, i18n, &field, &board.work_filter);
        let advanced = field == WorkFilterField::Advanced;
        if advanced && applied.is_none() {
            continue;
        }
        let summary = draft
            .as_ref()
            .map_or_else(|| applied.clone(), |draft| value_summary(app, i18n, &field, draft));
        if !label.to_lowercase().contains(query)
            && !summary.as_ref().is_some_and(|value| value.to_lowercase().contains(query))
            && !applied.as_ref().is_some_and(|value| value.to_lowercase().contains(query))
            && !value_matches(app, i18n, &field, query)
        {
            continue;
        }
        let active = board.work_filter_field.as_ref() == Some(&field);
        let message = if advanced {
            TaskBoardMessage::AdvancedWorkFilter(AdvancedWorkFilterAction::Open)
        } else {
            TaskBoardMessage::SelectWorkFilterField(field.clone())
        };
        let button = menu_button(icon, label, message.clone(), true, active, summary);
        let option: Element<'_, Message> = if narrow || advanced {
            button
        } else {
            let trigger = mouse_area(button).on_enter(message.into());
            if active {
                let panel = glass_popover(
                    field_controls(app, i18n, &field, true),
                    &app.appearance.glass_tokens,
                    256.0,
                    Padding::from([7, 0]),
                );
                SideOverlay::new(trigger, panel)
                    .show(true)
                    .gap(9.0)
                    .on_close(TaskBoardMessage::DismissWorkFilterField(field.clone()).into())
                    .on_mouse_exit(TaskBoardMessage::DismissWorkFilterField(field.clone()).into())
                    .into()
            } else {
                trigger.into()
            }
        };
        if applied.is_some() {
            enabled.push(option);
        } else if matches!(field, WorkFilterField::Property(_)) {
            properties.push(option);
        } else {
            available.push(option);
        }
    }
    if enabled.is_empty() && available.is_empty() && properties.is_empty() {
        return option_list(i18n, std::iter::empty());
    }
    let tokens = &app.appearance.glass_tokens;
    let mut options = column![].spacing(2).width(Length::Fill);
    if !enabled.is_empty() {
        options = options
            .push(
                container(text(i18n.__("已启用")).size(12).style(settings_muted_text_style))
                    .padding([5, 8]),
            )
            .extend(enabled);
        if !available.is_empty() || !properties.is_empty() {
            options = options.push(container(hairline_divider(tokens)).padding([3, 0]));
        }
    }
    if !available.is_empty() && !properties.is_empty() {
        available.push(container(hairline_divider(tokens)).padding([3, 0]).into());
    }
    options.extend(available).extend(properties).into()
}

fn value_matches(app: &App, i18n: I18n, field: &WorkFilterField, query: &str) -> bool {
    use desktop_task_board::work_views::{WorkDateField, WorkDateRange};
    let board = &app.task_board;
    let matches = |value: &str| value.to_lowercase().contains(query);
    match field {
        WorkFilterField::TaskType => task_type::matching(i18n, query).next().is_some(),
        WorkFilterField::Status => board
            .task_board_settings
            .workflow()
            .or_else(|| desktop_task_model::task_workflow_by_id(DEFAULT_TASK_WORKFLOW_ID))
            .is_some_and(|workflow| {
                workflow.statuses.iter().any(|status| {
                    status.enabled
                        && (matches(status.key())
                            || matches(&desktop_i18n::tasks::status_label(
                                i18n,
                                &status.label,
                                matches!(status.status, TaskStatus::Custom(_)),
                            )))
                })
            }),
        WorkFilterField::AgentRunning => {
            ["运行中", "空闲"].iter().any(|label| matches(i18n.__(label)))
        }
        WorkFilterField::ReadState => matches(i18n.__("未读")),
        WorkFilterField::Agent => {
            agent_choices(app, i18n).iter().any(|(key, label)| matches(key) || matches(label))
        }
        WorkFilterField::Priority => {
            WorkPriorityLevel::ALL.iter().any(|level| matches(i18n.__(level.label())))
        }
        WorkFilterField::Date => {
            [WorkDateField::Created, WorkDateField::Updated]
                .iter()
                .any(|field| matches(i18n.__(field.label())))
                || WorkDateRange::PRESETS.iter().any(|range| matches(i18n.__(range.label())))
                || matches(i18n.__("自定义日期或范围"))
        }
        WorkFilterField::Scope(scope) => {
            super::work_filter_scope::value_matches(app, i18n, *scope, query)
        }
        WorkFilterField::Label => {
            board.task_labels.iter().any(|label| !label.archived && matches(&label.name))
        }
        WorkFilterField::AffectedVersion | WorkFilterField::Release => board
            .task_releases
            .iter()
            .any(|release| !release.definition.archived && matches(&release.definition.name)),
        WorkFilterField::Module => board
            .task_modules
            .iter()
            .any(|module| !module.definition.archived && matches(&module.definition.name)),
        WorkFilterField::Property(id) => {
            matches(i18n.__("未设置"))
                || board.task_properties.iter().find(|property| &property.id == id).is_some_and(
                    |property| property.options.iter().any(|option| matches(&option.name)),
                )
        }
        WorkFilterField::Advanced => false,
    }
}

pub(super) fn advanced_values<'a>(
    app: &'a App,
    i18n: I18n,
    field: &WorkFilterField,
) -> Element<'a, Message> {
    let query = &app.task_board.work_filter_value_query;
    let mut content = column![].spacing(6);
    if field.has_search() {
        content = content.push(
            settings_text_input(i18n.__("搜索筛选值…"), query)
                .on_input(|value| TaskBoardMessage::SearchWorkFilterValue(value).into()),
        );
    }
    let height = if matches!(field, WorkFilterField::Date) { 320 } else { 170 };
    content
        .push(scroll_options(field_options(app, i18n, field, &query.trim().to_lowercase()), height))
        .into()
}

fn field_options<'a>(
    app: &'a App,
    i18n: I18n,
    field: &WorkFilterField,
    query: &str,
) -> Element<'a, Message> {
    let board = &app.task_board;
    let input = |label: &str, value: &str, index| {
        settings_text_input(i18n.__(label), value)
            .on_input(move |value| TaskBoardMessage::WorkViewFieldChanged(index, value).into())
    };
    let tokens = &app.appearance.glass_tokens;
    match field {
        WorkFilterField::TaskType => task_type_choices(app, i18n, query),
        WorkFilterField::Status => column![
            status_choices(app, i18n, query),
            hairline_divider(tokens),
            input("状态 key（空值不限）", &board.work_status_input, 1),
        ]
        .spacing(7)
        .into(),
        WorkFilterField::AgentRunning => running_choices(app, i18n),
        WorkFilterField::ReadState => unread_choice(app, i18n),
        WorkFilterField::Agent => column![
            csv_choices(i18n, agent_choices(app, i18n), &board.work_agent_input, 4, query),
            hairline_divider(tokens),
            input("智能体：builtin:标识, acp:标识", &board.work_agent_input, 4),
        ]
        .spacing(7)
        .into(),
        WorkFilterField::Priority => column![
            priority_choices(app, i18n),
            hairline_divider(tokens),
            input("最低优先级", &board.work_min_input, 2),
            input("最高优先级", &board.work_max_input, 3),
        ]
        .spacing(7)
        .into(),
        WorkFilterField::Date => super::work_filter_date::choices(board, i18n),
        WorkFilterField::Scope(scope) => {
            super::work_filter_scope::choices(app, i18n, *scope, query)
        }
        WorkFilterField::Label
        | WorkFilterField::AffectedVersion
        | WorkFilterField::Release
        | WorkFilterField::Module => {
            let version = field.version_field();
            let status = match version {
                Some(TaskVersionField::Affected) => board.work_affected_version_status,
                _ => board.work_release_status,
            };
            let (definitions, ids) = if let Some(version) = version {
                let ids = match version {
                    TaskVersionField::Affected => &board.work_affected_version_ids,
                    TaskVersionField::Release => &board.work_release_ids,
                };
                (
                    board
                        .task_releases
                        .iter()
                        .filter(|release| release.status == status)
                        .map(|release| &release.definition)
                        .collect::<Vec<_>>(),
                    ids,
                )
            } else if *field == WorkFilterField::Module {
                (
                    board.task_modules.iter().map(|module| &module.definition).collect::<Vec<_>>(),
                    &board.work_module_ids,
                )
            } else {
                (board.task_labels.iter().collect(), &board.work_label_ids)
            };
            let options = definitions.into_iter().filter_map(|label| {
                let selected = ids.contains(&label.id);
                let name = if label.archived {
                    format!("{} · {}", label.name, i18n.__("已归档"))
                } else {
                    label.name.clone()
                };
                if (!selected && label.archived) || !name.to_lowercase().contains(query) {
                    return None;
                }
                let mut content = row![desktop_task_board::board::task_label_badge(label)]
                    .spacing(6)
                    .align_y(Alignment::Center);
                if label.archived {
                    content = content
                        .push(text(i18n.__("已归档")).size(11).style(settings_muted_text_style));
                }
                Some(filter_choice(
                    content.into(),
                    selected,
                    match version {
                        Some(version) => {
                            TaskBoardMessage::ToggleWorkViewRelease(version, label.id.clone())
                        }
                        None if *field == WorkFilterField::Module => {
                            TaskBoardMessage::ToggleWorkViewModule(label.id.clone())
                        }
                        None => TaskBoardMessage::ToggleWorkViewLabel(label.id.clone()),
                    },
                ))
            });
            let options = option_list(i18n, options);
            if let Some(version) = version {
                column![
                    desktop_task_board::board::release_tabs(i18n, version, status, |status| {
                        TaskBoardMessage::PickWorkReleaseStatus(version, status).into()
                    }),
                    options,
                ]
                .spacing(5)
                .into()
            } else {
                options
            }
        }
        WorkFilterField::Property(id) => {
            match board.task_properties.iter().find(|property| &property.id == id) {
                Some(property) => super::properties::quick_filter_property(app, property),
                None => super::properties::missing_filter_property(app, i18n, id),
            }
        }
        WorkFilterField::Advanced => iced::widget::Space::new().into(),
    }
}

fn task_type_operator(app: &App, i18n: I18n) -> Element<'static, Message> {
    operator(
        i18n,
        app.task_board.work_task_type_excluded,
        TaskBoardMessage::SetWorkFilterTaskTypeExcluded,
    )
}

fn status_operator(app: &App, i18n: I18n) -> Element<'static, Message> {
    operator(
        i18n,
        app.task_board.work_status_excluded,
        TaskBoardMessage::SetWorkFilterStatusExcluded,
    )
}

fn priority_operator(app: &App, i18n: I18n) -> Element<'static, Message> {
    operator(
        i18n,
        app.task_board.work_priority_excluded,
        TaskBoardMessage::SetWorkFilterPriorityExcluded,
    )
}

fn scope_operator(app: &App, i18n: I18n, field: WorkScopeField) -> Element<'static, Message> {
    let excluded = app
        .task_board
        .work_scope_selections
        .get(&field)
        .is_some_and(|selection| selection.excluded);
    operator(i18n, excluded, |excluded| TaskBoardMessage::SetWorkScopeExcluded(field, excluded))
}

fn label_operator(app: &App, i18n: I18n) -> Element<'static, Message> {
    operator(
        i18n,
        app.task_board.work_labels_excluded,
        TaskBoardMessage::SetWorkFilterLabelsExcluded,
    )
}

fn release_operator(app: &App, i18n: I18n, field: TaskVersionField) -> Element<'static, Message> {
    let excluded = match field {
        TaskVersionField::Affected => app.task_board.work_affected_versions_excluded,
        TaskVersionField::Release => app.task_board.work_releases_excluded,
    };
    operator(i18n, excluded, |excluded| {
        TaskBoardMessage::SetWorkFilterReleasesExcluded(field, excluded)
    })
}

fn module_operator(app: &App, i18n: I18n) -> Element<'static, Message> {
    operator(
        i18n,
        app.task_board.work_modules_excluded,
        TaskBoardMessage::SetWorkFilterModulesExcluded,
    )
}

fn operator(
    i18n: I18n,
    is_excluded: bool,
    set_excluded: impl Fn(bool) -> TaskBoardMessage,
) -> Element<'static, Message> {
    let buttons = [(false, "是"), (true, "不是")].into_iter().map(|(excluded, label)| {
        let selected = is_excluded == excluded;
        button(text(i18n.__(label)).size(13))
            .padding([5, 10])
            .width(Length::Fill)
            .style(move |theme, status| operator_button_style(theme, status, selected))
            .on_press(set_excluded(excluded).into())
            .into()
    });
    container(row(buttons).spacing(3))
        .padding(3)
        .style(|theme: &Theme| {
            container::Style::default()
                .background(theme.palette().text.scale_alpha(0.06))
                .border(iced::border::rounded(8))
        })
        .into()
}

fn operator_button_style(theme: &Theme, status: button::Status, selected: bool) -> button::Style {
    let mut style = settings_segment_button_style(theme, status, selected);
    let palette = theme.palette();
    let dark = theme.extended_palette().is_dark;
    style.background = if status == button::Status::Pressed {
        Some(palette.text.scale_alpha(0.16).into())
    } else if selected {
        Some(if dark { palette.text.scale_alpha(0.11) } else { Color::WHITE }.into())
    } else if status == button::Status::Hovered {
        Some(palette.text.scale_alpha(0.07).into())
    } else {
        None
    };
    style.text_color = palette.text.scale_alpha(if selected { 1.0 } else { 0.72 });
    style.border = iced::border::rounded(6);
    if selected && !dark {
        style.shadow = Shadow {
            color: Color::BLACK.scale_alpha(0.08),
            offset: Vector::new(0.0, 1.0),
            blur_radius: 3.0,
        };
    }
    style
}

fn unread_choice(app: &App, i18n: I18n) -> Element<'static, Message> {
    let checked = app.task_board.work_unread_only;
    marked_choice(
        i18n.__("未读"),
        accent_dot(),
        checked,
        TaskBoardMessage::SetWorkFilterUnread(!checked),
    )
}

fn priority_choices(app: &App, i18n: I18n) -> Element<'static, Message> {
    column(WorkPriorityLevel::ALL.map(|level| {
        marked_choice(
            i18n.__(level.label()),
            priority_marker(level),
            app.task_board.work_priority_levels.contains(&level),
            TaskBoardMessage::ToggleWorkFilterPriority(level),
        )
    }))
    .spacing(3)
    .into()
}

pub(super) fn priority_label(i18n: I18n, levels: &[WorkPriorityLevel], excluded: bool) -> String {
    let label = match levels {
        [level] => i18n.__(level.label()).to_owned(),
        _ => i18n.format("%u 个优先级", &[levels.len().into()]).expect("valid priority count"),
    };
    if excluded { format!("{} {label}", i18n.__("排除")) } else { label }
}

pub(super) fn priority_marker(level: WorkPriorityLevel) -> Element<'static, Message> {
    let (color, symbol) = match level {
        WorkPriorityLevel::None => {
            return text("–").size(14).style(settings_muted_text_style).into();
        }
        WorkPriorityLevel::Urgent => (Color::from_rgb8(218, 59, 65), Some("!")),
        WorkPriorityLevel::High => (Color::from_rgb8(226, 116, 25), None),
        WorkPriorityLevel::Medium => (Color::from_rgb8(203, 145, 20), None),
        WorkPriorityLevel::Low => (Color::from_rgb8(75, 140, 212), None),
    };
    if let Some(symbol) = symbol {
        return container(text(symbol).size(11).color(Color::WHITE))
            .width(13)
            .height(13)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(move |_| {
                container::Style::default()
                    .background(color)
                    .border(iced::Border { radius: 3.0.into(), ..Default::default() })
            })
            .into();
    }
    icon_svg(Icon::BarChartFill, 13.0)
        .style(move |_, _| iced::widget::svg::Style { color: Some(color) })
        .into()
}

fn accent_dot() -> Element<'static, Message> {
    container(iced::widget::Space::new().width(6).height(6))
        .style(|theme: &iced::Theme| {
            container::Style::default()
                .background(theme.palette().primary)
                .border(iced::Border { radius: 3.0.into(), ..Default::default() })
        })
        .into()
}

pub(super) fn marked_choice(
    label: &str,
    marker: Element<'static, Message>,
    checked: bool,
    message: TaskBoardMessage,
) -> Element<'static, Message> {
    filter_choice(
        row![
            container(marker).width(15).align_x(Alignment::Center),
            SingleLineLabel::new(label.to_owned(), 13.0),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into(),
        checked,
        message,
    )
}

pub(super) fn filter_choice<'a>(
    content: Element<'a, Message>,
    checked: bool,
    message: TaskBoardMessage,
) -> Element<'a, Message> {
    button(row![choice_mark(checked), content].spacing(8).align_y(Alignment::Center))
        .padding([6, 7])
        .width(Length::Fill)
        .style(move |theme, status| filter_row_style(theme, status, checked))
        .on_press(message.into())
        .into()
}

fn choice_mark(checked: bool) -> Element<'static, Message> {
    let check: Element<'static, Message> = if checked {
        icon_svg(Icon::Check, 13.0)
            .style(|theme: &Theme, _| iced::widget::svg::Style {
                color: Some(theme.palette().background),
            })
            .into()
    } else {
        iced::widget::Space::new().into()
    };
    container(check)
        .width(16)
        .height(16)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |theme: &Theme| {
            let ink = theme.palette().text;
            container::Style {
                background: checked.then(|| ink.into()),
                border: Border { width: 1.0, color: ink.scale_alpha(0.45), radius: 4.0.into() },
                ..Default::default()
            }
        })
        .into()
}

fn filter_row_style(theme: &Theme, status: button::Status, selected: bool) -> button::Style {
    let mut style = rounded_action_btn_style(theme, status);
    let ink = theme.palette().text;
    style.background = match status {
        button::Status::Pressed => Some(ink.scale_alpha(0.13).into()),
        button::Status::Hovered => Some(ink.scale_alpha(if selected { 0.10 } else { 0.06 }).into()),
        _ if selected => Some(ink.scale_alpha(0.075).into()),
        _ => None,
    };
    style.text_color = ink;
    style.border = iced::border::rounded(6);
    style
}

fn running_choices(app: &App, i18n: I18n) -> Element<'static, Message> {
    let rows = [(true, "运行中"), (false, "空闲")].into_iter().map(|(running, label)| {
        let checked = app.task_board.work_filter_agent_running == Some(running);
        filter_choice(
            text(i18n.__(label)).size(13).into(),
            checked,
            TaskBoardMessage::SetWorkFilterAgentRunning((!checked).then_some(running)),
        )
    });
    column(rows).spacing(2).into()
}

fn task_type_choices(app: &App, i18n: I18n, query: &str) -> Element<'static, Message> {
    let board = &app.task_board;
    let mut counts = HashMap::new();
    for task in board.task_board_tasks.iter().filter(|task| !task.deleted && !task.archived) {
        *counts.entry(task.task_type).or_insert(0_usize) += 1;
    }
    let rows = task_type::matching(i18n, query).map(|kind| {
        counted_choice(
            i18n,
            task_type::label(i18n, kind).to_owned(),
            task_type::icon(kind),
            counts.get(&kind).copied(),
            board.work_task_types.contains(&kind),
            TaskBoardMessage::ToggleWorkFilterTaskType(kind),
        )
    });
    option_list(i18n, rows)
}

fn status_choices(app: &App, i18n: I18n, query: &str) -> Element<'static, Message> {
    let board = &app.task_board;
    let selected = csv_values(&board.work_status_input);
    let workflow = board
        .task_board_settings
        .workflow()
        .or_else(|| desktop_task_model::task_workflow_by_id(DEFAULT_TASK_WORKFLOW_ID));
    let mut counts = HashMap::<TaskStatus, usize>::new();
    for task in board.task_board_tasks.iter().filter(|task| !task.deleted && !task.archived) {
        *counts.entry(task.status).or_default() += 1;
    }
    let mut options = workflow
        .into_iter()
        .flat_map(|workflow| workflow.statuses.into_iter())
        .filter(|status| status.enabled || selected.iter().any(|key| key == status.key()))
        .map(|status| {
            let key = status.key().to_owned();
            let label = desktop_i18n::tasks::status_label(
                i18n,
                &status.label,
                matches!(status.status, TaskStatus::Custom(_)),
            );
            (key, label, Some(status.status))
        })
        .collect::<Vec<_>>();
    for value in &selected {
        if !options.iter().any(|(key, _, _)| key == value) {
            options.push((value.clone(), value.clone(), None));
        }
    }
    let rows = options
        .into_iter()
        .filter(|(key, label, _)| {
            label.to_lowercase().contains(query) || key.to_lowercase().contains(query)
        })
        .map(|(key, label, status)| {
            let checked = selected.contains(&key);
            let marker: Element<'static, Message> = status.map_or_else(
                || iced::widget::Space::new().into(),
                desktop_task_board::board::task_status_marker,
            );
            counted_choice(
                i18n,
                label,
                marker,
                status.and_then(|status| counts.get(&status)).copied(),
                checked,
                change_csv_choice(1, &selected, &key, !checked),
            )
        });
    option_list(i18n, rows)
}

fn counted_choice(
    i18n: I18n,
    label: String,
    marker: Element<'static, Message>,
    count: Option<usize>,
    checked: bool,
    message: TaskBoardMessage,
) -> Element<'static, Message> {
    let mut item = row![
        container(marker).width(16).align_x(Alignment::Center),
        SingleLineLabel::new(label, 13.0),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if let Some(count) = count {
        let summary = i18n.format("%u 个任务", &[count.into()]).expect("valid task count");
        item = item.push(
            text(summary).size(11).wrapping(text::Wrapping::None).style(settings_muted_text_style),
        );
    }
    filter_choice(item.into(), checked, message)
}

pub(super) fn agent_choices(app: &App, i18n: I18n) -> Vec<(String, String)> {
    let mut agents = BTreeMap::new();
    agents.insert(format!("builtin:{TASK_AGENT_MAIN}"), i18n.__("主智能体").to_owned());
    for entry in &app.agents_settings.entries {
        agents.insert(format!("builtin:{}", entry.key), entry.label.clone());
    }
    let acp_ids =
        app.acp_settings.catalog.keys().map(String::as_str).chain(
            app.task_board.task_board_tasks.iter().filter_map(|task| task.acp_agent.as_deref()),
        );
    for id in acp_ids.filter_map(desktop_task_model::normalize_task_acp_agent_input) {
        agents
            .entry(format!("acp:{id}"))
            .or_insert_with(|| desktop_task_board::draft::task_acp_agent_label(Some(&id)));
    }
    for id in app.task_board.task_board_tasks.iter().filter_map(|task| task.agent.as_deref()) {
        agents.entry(format!("builtin:{id}")).or_insert_with(|| id.to_owned());
    }
    agents.into_iter().collect()
}

fn csv_choices(
    i18n: I18n,
    mut options: Vec<(String, String)>,
    input: &str,
    index: u8,
    query: &str,
) -> Element<'static, Message> {
    let selected = csv_values(input);
    for value in &selected {
        if !options.iter().any(|(key, _)| key == value) {
            options.push((value.clone(), value.clone()));
        }
    }
    let rows = options
        .into_iter()
        .filter(|(key, label)| {
            label.to_lowercase().contains(query) || key.to_lowercase().contains(query)
        })
        .map(|(key, label)| {
            let checked = selected.contains(&key);
            filter_choice(
                SingleLineLabel::new(label, 13.0).into(),
                checked,
                change_csv_choice(index, &selected, &key, !checked),
            )
        });
    option_list(i18n, rows)
}

fn csv_values(input: &str) -> Vec<String> {
    input.split(',').map(str::trim).filter(|value| !value.is_empty()).map(str::to_owned).collect()
}

fn change_csv_choice(index: u8, selected: &[String], key: &str, checked: bool) -> TaskBoardMessage {
    let mut values = selected.to_vec();
    values.retain(|value| value != key);
    if checked {
        values.push(key.to_owned());
    }
    TaskBoardMessage::WorkViewFieldChanged(index, values.join(", "))
}

fn option_list<'a>(
    i18n: I18n,
    options: impl Iterator<Item = Element<'a, Message>>,
) -> Element<'a, Message> {
    let mut options = options.peekable();
    if options.peek().is_none() {
        return container(
            text(i18n.__("没有匹配的筛选项")).size(13).style(settings_muted_text_style),
        )
        .padding([7, 4])
        .into();
    }
    column(options).spacing(2).width(Length::Fill).into()
}

pub(super) fn menu_row(
    icon: Icon,
    label: String,
    message: TaskBoardMessage,
    submenu: bool,
) -> Element<'static, Message> {
    menu_button(icon, label, message, submenu, false, None)
}

fn menu_button(
    icon: Icon,
    label: String,
    message: TaskBoardMessage,
    submenu: bool,
    active: bool,
    summary: Option<String>,
) -> Element<'static, Message> {
    let mut content =
        row![icon_svg(icon, 15.0).style(icon_btn_svg_style), SingleLineLabel::new(label, 13.0),]
            .spacing(8)
            .align_y(Alignment::Center);
    if let Some(summary) = summary {
        content = content.push(
            container(SingleLineLabel::new(summary, 12.0).shrink()).max_width(115).style(|theme| {
                container::Style {
                    text_color: settings_muted_text_style(theme).color,
                    ..Default::default()
                }
            }),
        );
    }
    if submenu {
        content = content.push(icon_svg(Icon::ChevronRight, 12.0).style(super::style::muted_icon));
    }
    button(content)
        .padding([6, 8])
        .width(Length::Fill)
        .style(move |theme, status| {
            if submenu {
                filter_row_style(theme, status, active)
            } else {
                super::style::navigation_button(theme, status, false)
            }
        })
        .on_press(message.into())
        .into()
}

#[cfg(test)]
#[path = "work_filter_picker_tests.rs"]
mod work_filter_picker_tests;

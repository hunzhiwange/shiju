use super::{
    Choice, available_choice, change, select_choices, setting, style, toolbar_icon,
    translated_choices, work_filter_picker,
};
use crate::app::components::system_settings_common::{
    settings_divider, settings_muted_text_style, settings_text_input, settings_toggle,
};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_task_board::work_views::{
    TableColumn, TableGrouping, WorkDisplay, WorkTableColumnsAnchor,
};
use desktop_ui_controls::overlays::BelowOverlay;
use desktop_ui_controls::tooltip::tooltip_dark_style;
use iced::widget::{Row, Space, button, column, container, row, text, tooltip};
use iced::{Alignment, Element, Font, Length, Theme};
use vw_api_agent_scheduler::{AgentSchedulerTaskPropertyDto, AgentSchedulerTaskPropertyKind};

pub(in crate::app) const WORK_TABLE_COLUMNS_SEARCH_ID: &str = "task-board-table-columns-search";

pub(super) fn grouping<'a>(
    i18n: I18n,
    display: &'a WorkDisplay,
    properties: &[AgentSchedulerTaskPropertyDto],
) -> Row<'a, Message> {
    let mut choices = translated_choices(
        i18n,
        [
            (TableGrouping::None, "不分组"),
            (TableGrouping::Status, "状态"),
            (TableGrouping::Assignee, "负责人"),
            (TableGrouping::Project, "项目"),
        ],
    );
    choices.extend(
        properties
            .iter()
            .filter(|property| {
                !property.archived
                    && matches!(
                        property.kind,
                        AgentSchedulerTaskPropertyKind::SingleSelect
                            | AgentSchedulerTaskPropertyKind::Checkbox
                    )
            })
            .map(|property| Choice {
                value: TableGrouping::Property(property.id.clone()),
                label: property.name.clone(),
            }),
    );
    let current = available_choice(&choices, &display.table_grouping, TableGrouping::None);
    setting(
        i18n.__("分组"),
        select_choices(choices, &current, move |grouping| {
            change(display, |options| options.table_grouping = grouping)
        }),
    )
}

pub(super) fn options<'a>(
    app: &'a App,
    i18n: I18n,
    display: &'a WorkDisplay,
) -> Element<'a, Message> {
    let hierarchy = row![
        column![
            text(i18n.__("层级")).size(13).style(settings_muted_text_style),
            text(i18n.__("将子任务嵌套显示在父任务下方")).size(12).style(settings_muted_text_style),
        ]
        .spacing(3)
        .width(Length::Fill),
        settings_toggle(display.table_hierarchy).on_toggle(move |enabled| {
            change(display, |options| options.table_hierarchy = enabled)
        }),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    column![
        text(i18n.__("表格选项"))
            .size(14)
            .font(Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT }),
        hierarchy,
        setting(i18n.__("列"), column_picker(app, i18n, display)),
    ]
    .spacing(11)
    .into()
}

fn column_picker<'a>(app: &'a App, i18n: I18n, display: &'a WorkDisplay) -> Element<'a, Message> {
    let properties = &app.task_board.task_properties;
    let visible = 1
        + TableColumn::ALL.into_iter().filter(|column| display.shows_table_column(*column)).count()
        + properties
            .iter()
            .filter(|field| !field.archived && display.table_property_ids.contains(&field.id))
            .count();
    let label = i18n.format("显示 %u 列", &[visible.into()]).expect("valid table column count");
    let anchor = WorkTableColumnsAnchor::Options;
    let query = column_query(app, &anchor);
    let open = query.is_some();
    let trigger = button(
        row![text(label).size(13).width(Length::Fill), toolbar_icon(Icon::ChevronDown, 12.0),]
            .spacing(8)
            .align_y(Alignment::Center),
    )
    .width(145)
    .padding([6, 10])
    .style(move |theme: &Theme, status| {
        let mut style = style::quiet_action(theme, status);
        let ink = theme.palette().text;
        style.border.color = ink.scale_alpha(0.12);
        style.border.width = 1.0;
        if open {
            style.background = Some(ink.scale_alpha(0.07).into());
        }
        style
    })
    .on_press(TaskBoardMessage::ShowWorkTableColumns((!open).then_some(anchor)).into());
    let Some(query) = query else { return trigger.into() };
    column_overlay(trigger.into(), column_menu(i18n, display, properties, query))
}

pub(in crate::app::views::task_board) fn header_column_picker<'a>(
    app: &'a App,
    foreign_project_path: Option<&str>,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let anchor = WorkTableColumnsAnchor::Header(foreign_project_path.map(str::to_owned));
    let query = column_query(app, &anchor);
    let trigger = button(toolbar_icon(Icon::Plus, 14.0))
        .padding(6)
        .style(style::quiet_action)
        .on_press(TaskBoardMessage::ShowWorkTableColumns(query.is_none().then_some(anchor)).into());
    if let Some(query) = query {
        let properties = if foreign_project_path.is_none() {
            app.task_board.task_properties.as_slice()
        } else {
            &[]
        };
        column_overlay(
            trigger.into(),
            column_menu(i18n, app.task_board.work_display_options(), properties, query),
        )
    } else {
        tooltip(trigger, text(i18n.__("添加列")).size(12), tooltip::Position::Top)
            .gap(4)
            .padding(6)
            .style(tooltip_dark_style)
            .into()
    }
}

fn column_query<'a>(app: &'a App, anchor: &WorkTableColumnsAnchor) -> Option<&'a str> {
    app.task_board
        .work_table_columns_menu
        .as_ref()
        .and_then(|(open, query)| (open == anchor).then_some(query.as_str()))
}

fn column_overlay<'a>(
    anchor: Element<'a, Message>,
    menu: Element<'a, Message>,
) -> Element<'a, Message> {
    BelowOverlay::new(anchor, menu)
        .show(true)
        .align_right(true)
        .within_window()
        .gap(4.0)
        .dismiss_on_escape()
        .on_close(TaskBoardMessage::ShowWorkTableColumns(None).into())
        .into()
}

fn column_menu<'a>(
    i18n: I18n,
    display: &WorkDisplay,
    properties: &[AgentSchedulerTaskPropertyDto],
    query: &str,
) -> Element<'a, Message> {
    let search = settings_text_input(i18n.__("搜索列…"), query)
        .id(WORK_TABLE_COLUMNS_SEARCH_ID)
        .width(Length::Fill)
        .on_input(|query| TaskBoardMessage::SearchWorkTableColumns(query).into());
    let query = query.trim().to_lowercase();
    let title = i18n.__("任务");
    let mut options = column![].spacing(1).width(Length::Fill);
    let mut has_builtin = title.to_lowercase().contains(&query);
    if has_builtin {
        options = options.push(section(i18n.__("任务属性")));
        options = options.push(column_choice(title, true, None));
    }
    for field in TableColumn::ALL {
        let label = i18n.__(field.label());
        if !label.to_lowercase().contains(&query) {
            continue;
        }
        if !has_builtin {
            options = options.push(section(i18n.__("任务属性")));
            has_builtin = true;
        }
        let visible = display.shows_table_column(field);
        let action = (!field.is_required()).then(|| {
            change(display, |options| {
                options.table_columns = TableColumn::ALL
                    .into_iter()
                    .filter(|column| {
                        if *column == field {
                            !visible
                        } else {
                            options.table_columns.contains(column)
                        }
                    })
                    .collect();
            })
        });
        options = options.push(column_choice(label, visible, action));
    }
    let mut properties = properties
        .iter()
        .filter(|field| !field.archived && field.name.to_lowercase().contains(&query))
        .peekable();
    if properties.peek().is_some() {
        if has_builtin {
            options = options.push(settings_divider());
        }
        options = options.push(section(i18n.__("自定义属性")));
        for field in properties {
            let visible = display.table_property_ids.contains(&field.id);
            let toggle = change(display, |options| {
                if visible {
                    options.table_property_ids.retain(|id| id != &field.id);
                } else {
                    options.table_property_ids.push(field.id.clone());
                }
            });
            options = options.push(column_choice(field.name.clone(), visible, Some(toggle)));
        }
    } else if !has_builtin {
        options = options.push(
            container(text(i18n.__("无匹配选项")).size(12).style(settings_muted_text_style))
                .padding([8, 7]),
        );
    }
    container(
        column![
            container(search).padding([2, 8]),
            settings_divider(),
            work_filter_picker::scroll_options(options.into(), 282),
        ]
        .spacing(3),
    )
    .width(236)
    .padding([6, 0])
    .style(work_filter_picker::popover_surface)
    .into()
}

fn section(label: &'static str) -> Element<'static, Message> {
    container(text(label).size(12).style(settings_muted_text_style)).padding([4, 7]).into()
}

fn column_choice(
    label: impl Into<String>,
    checked: bool,
    message: Option<Message>,
) -> Element<'static, Message> {
    let mark: Element<'static, Message> = if checked {
        toolbar_icon(Icon::Check, 13.0).into()
    } else {
        Space::new().width(13).into()
    };
    let row = row![text(label.into()).size(13).width(Length::Fill), mark]
        .spacing(6)
        .align_y(Alignment::Center);
    if let Some(message) = message {
        button(row)
            .width(Length::Fill)
            .padding([6, 7])
            .style(style::quiet_action)
            .on_press(message)
            .into()
    } else {
        container(row)
            .width(Length::Fill)
            .padding([6, 7])
            .style(|theme| {
                container::Style::default().color(theme.palette().text.scale_alpha(0.58))
            })
            .into()
    }
}

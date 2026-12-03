use super::{
    Choice, available_choice, change, select_choices, setting, style, toolbar_icon,
    translated_choices, work_filter_picker,
};
use crate::app::Message;
use crate::app::components::system_settings_common::{
    settings_muted_text_style, settings_text_input, settings_toggle,
};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use desktop_assets::assets::Icon;
use desktop_task_board::work_views::{TableColumn, TableGrouping, WorkDisplay};
use desktop_ui_controls::overlays::BelowOverlay;
use iced::widget::{Row, Space, button, column, container, row, text};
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
    i18n: I18n,
    display: &'a WorkDisplay,
    columns_query: Option<&'a str>,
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
        setting(i18n.__("列"), column_picker(i18n, display, columns_query)),
    ]
    .spacing(11)
    .into()
}

fn column_picker<'a>(
    i18n: I18n,
    display: &'a WorkDisplay,
    query: Option<&'a str>,
) -> Element<'a, Message> {
    let visible = 1 + TableColumn::ALL
        .into_iter()
        .filter(|column| display.shows_table_column(*column))
        .count();
    let label = i18n.format("显示 %u 列", &[visible.into()]).expect("valid table column count");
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
    .on_press(TaskBoardMessage::ShowWorkTableColumns(!open).into());
    let Some(query) = query else { return trigger.into() };
    BelowOverlay::new(trigger, column_menu(i18n, display, query))
        .show(true)
        .align_right(true)
        .within_window()
        .gap(4.0)
        .dismiss_on_escape()
        .on_close(TaskBoardMessage::ShowWorkTableColumns(false).into())
        .into()
}

fn column_menu<'a>(i18n: I18n, display: &WorkDisplay, query: &'a str) -> Element<'a, Message> {
    let search = settings_text_input(i18n.__("搜索列…"), query)
        .id(WORK_TABLE_COLUMNS_SEARCH_ID)
        .width(Length::Fill)
        .on_input(|query| TaskBoardMessage::SearchWorkTableColumns(query).into());
    let query = query.trim().to_lowercase();
    let title = i18n.__("任务");
    let mut options = column![].spacing(1).width(Length::Fill);
    let mut matches = title.to_lowercase().contains(&query);
    if matches {
        options = options.push(column_choice(title, true, None));
    }
    for field in TableColumn::ALL {
        let label = i18n.__(field.label());
        if !label.to_lowercase().contains(&query) {
            continue;
        }
        matches = true;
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
    if !matches {
        options = options.push(
            container(text(i18n.__("无匹配选项")).size(12).style(settings_muted_text_style))
                .padding([8, 7]),
        );
    }
    container(
        column![
            container(search).padding([2, 8]),
            container(text(i18n.__("任务属性")).size(12).style(settings_muted_text_style))
                .padding([3, 14]),
            work_filter_picker::scroll_options(options.into(), 282),
        ]
        .spacing(3),
    )
    .width(236)
    .padding([6, 0])
    .style(work_filter_picker::popover_surface)
    .into()
}

fn column_choice(
    label: &'static str,
    checked: bool,
    message: Option<Message>,
) -> Element<'static, Message> {
    let mark: Element<'static, Message> = if checked {
        toolbar_icon(Icon::Check, 13.0).into()
    } else {
        Space::new().width(13).into()
    };
    let row =
        row![text(label).size(13).width(Length::Fill), mark].spacing(6).align_y(Alignment::Center);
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

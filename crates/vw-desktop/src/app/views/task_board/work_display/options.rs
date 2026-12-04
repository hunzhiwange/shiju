use super::toolbar_icon;
use crate::app::components::system_settings_common::{
    settings_muted_text_style, settings_select, settings_toggle,
};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::views::task_board::{style, work_filter_picker};
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_task_board::board::task_status_marker;
use desktop_task_board::work_views::{
    KanbanCardField, KanbanGrouping, LaneGrouping, TableGrouping, TaskBoardViewMode, WorkDisplay,
    WorkSort,
};
use desktop_task_model::{StatusRole, TaskStatus, default_task_workflow};
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::tooltip::tooltip_dark_style;
use iced::widget::{Row, button, column, container, row, scrollable, text, tooltip};
use iced::{Alignment, Border, Element, Font, Length, Theme};
use std::fmt;
use vw_api_agent_scheduler::{AgentSchedulerTaskPropertyDto, AgentSchedulerTaskPropertyKind};

#[path = "table.rs"]
mod table;
pub(in crate::app) use table::WORK_TABLE_COLUMNS_SEARCH_ID;
pub(in crate::app::views::task_board) use table::header_column_picker;

const MODES: [(TaskBoardViewMode, &str); 6] = [
    (TaskBoardViewMode::Detailed, "详细"),
    (TaskBoardViewMode::Kanban, "看板"),
    (TaskBoardViewMode::List, "列表"),
    (TaskBoardViewMode::Table, "表格"),
    (TaskBoardViewMode::Swimlane, "泳道"),
    (TaskBoardViewMode::Gantt, "甘特图"),
];
const SORTS: [(WorkSort, &str); 11] = [
    (WorkSort::Manual, "手动"),
    (WorkSort::TaskType, "任务类型"),
    (WorkSort::Status, "状态"),
    (WorkSort::Priority, "优先级"),
    (WorkSort::StartDate, "开始日期"),
    (WorkSort::DueDate, "截止日期"),
    (WorkSort::Created, "创建时间"),
    (WorkSort::Updated, "更新时间"),
    (WorkSort::Viewed, "查看时间"),
    (WorkSort::Resolved, "解决时间"),
    (WorkSort::Title, "标题"),
];
const CARD_FIELDS: [(KanbanCardField, &str); 9] = [
    (KanbanCardField::Priority, "优先级"),
    (KanbanCardField::Description, "描述"),
    (KanbanCardField::Assignee, "负责人"),
    (KanbanCardField::StartDate, "开始日期"),
    (KanbanCardField::DueDate, "截止日期"),
    (KanbanCardField::Project, "项目"),
    (KanbanCardField::Labels, "标签"),
    (KanbanCardField::SubtaskProgress, "子任务进度"),
    (KanbanCardField::PullRequest, "拉取请求"),
];

pub(in crate::app::views::task_board) fn mode_icon(mode: TaskBoardViewMode) -> Icon {
    match mode {
        TaskBoardViewMode::Detailed => Icon::LayoutSidebar,
        TaskBoardViewMode::Kanban => Icon::LayoutThreeColumns,
        TaskBoardViewMode::List => Icon::ListUl,
        TaskBoardViewMode::Table => Icon::Grid1x2,
        TaskBoardViewMode::Swimlane => Icon::AlignMiddle,
        TaskBoardViewMode::Gantt => Icon::Calendar,
    }
}

pub(in crate::app::views::task_board) fn display_options(
    app: &App,
    i18n: I18n,
) -> Element<'_, Message> {
    let board = &app.task_board;
    let mode = board.work_display_mode();
    let display = board.work_display_options();
    let has_status_columns = display.has_status_columns(mode);
    let mut controls = column![].spacing(11).width(Length::Fill);
    match mode {
        TaskBoardViewMode::Kanban => {
            let choices = [(KanbanGrouping::Status, "状态"), (KanbanGrouping::Assignee, "负责人")];
            controls = controls.push(setting(
                i18n.__("分组"),
                select(i18n, choices, display.kanban_grouping, move |kanban_grouping| {
                    change(display, |options| options.kanban_grouping = kanban_grouping)
                }),
            ));
        }
        TaskBoardViewMode::Swimlane => {
            let choices = [
                (LaneGrouping::ParentTask, "父任务"),
                (LaneGrouping::Project, "项目"),
                (LaneGrouping::Assignee, "负责人"),
                (LaneGrouping::Agent, "执行智能体"),
            ];
            controls = controls.push(setting(
                i18n.__("分组"),
                select(i18n, choices, display.lane_grouping, move |lane_grouping| {
                    change(display, |options| options.lane_grouping = lane_grouping)
                }),
            ));
        }
        TaskBoardViewMode::Table => {
            controls = controls.push(table::grouping(i18n, display, &board.task_properties));
        }
        TaskBoardViewMode::Detailed | TaskBoardViewMode::List | TaskBoardViewMode::Gantt => {}
    }
    let direction = tooltip(
        button(toolbar_icon(if display.ascending { Icon::ArrowUp } else { Icon::ArrowDown }, 14.0))
            .padding(7)
            .style(style::quiet_action)
            .on_press_maybe(
                (display.sort != WorkSort::Manual || mode == TaskBoardViewMode::Gantt)
                    .then(|| change(display, |options| options.ascending = !options.ascending)),
            ),
        text(i18n.__(if display.ascending { "升序" } else { "降序" })).size(12),
        tooltip::Position::Top,
    )
    .padding(7)
    .style(tooltip_dark_style);
    let sort = if matches!(
        mode,
        TaskBoardViewMode::Detailed | TaskBoardViewMode::Table | TaskBoardViewMode::Gantt
    ) {
        sort_with_properties(i18n, display, &board.task_properties)
    } else {
        select(i18n, SORTS, display.sort.clone(), move |sort| {
            change_sort(display, sort)
        })
    };
    controls = controls
        .push(setting(i18n.__("排序"), row![direction, sort].spacing(4).align_y(Alignment::Center)))
        .push(setting(
            i18n.__("显示子任务"),
            settings_toggle(display.show_subtasks).on_toggle(move |show_subtasks| {
                change(display, |options| options.show_subtasks = show_subtasks)
            }),
        ));

    if has_status_columns
        || (mode == TaskBoardViewMode::Table && display.table_grouping == TableGrouping::Status)
    {
        let scoped = has_status_columns && board.work_status_filtered();
        controls = controls.push(setting(
            i18n.__("隐藏空状态"),
            settings_toggle(scoped || display.hide_empty_statuses).on_toggle_maybe(
                (!scoped).then_some(move |hide_empty_statuses| {
                    change(display, |options| options.hide_empty_statuses = hide_empty_statuses)
                }),
            ),
        ));
    }
    let card_heading = match mode {
        TaskBoardViewMode::Kanban => Some("看板选项"),
        TaskBoardViewMode::List => Some("列表选项"),
        TaskBoardViewMode::Swimlane => Some("泳道选项"),
        TaskBoardViewMode::Detailed | TaskBoardViewMode::Table | TaskBoardViewMode::Gantt => None,
    };
    if let Some(heading) = card_heading {
        let mut options = column![
            text(i18n.__(heading))
                .size(14)
                .font(Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT }),
        ]
        .spacing(10);
        if has_status_columns {
            options = options.push(column_options(app, i18n, display));
        }
        controls = controls.push(options.push(card_options(app, i18n, mode, display)));
    } else if mode == TaskBoardViewMode::Table {
        controls =
            controls.push(table::options(app, i18n, display));
    }

    container(
        column![
            mode_picker(i18n, mode),
            scrollable(controls).height(Length::Shrink).direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(4).scroller_width(4),
            )),
        ]
        .spacing(12),
    )
    .width(416)
    .max_height(480)
    .padding(12)
    .style(work_filter_picker::popover_surface)
    .into()
}

fn mode_picker(i18n: I18n, current: TaskBoardViewMode) -> Element<'static, Message> {
    let tabs = row(MODES.into_iter().map(|(mode, label)| {
        button(
            column![
                toolbar_icon(mode_icon(mode), 16.0),
                text(i18n.__(label)).size(12).align_x(Alignment::Center)
            ]
            .spacing(4)
            .width(Length::Fill)
            .align_x(Alignment::Center),
        )
        .width(Length::FillPortion(1))
        .padding([6, 3])
        .style(move |theme, status| {
            let mut style = style::quiet_action(theme, status);
            if mode == current {
                style.background = Some(theme.palette().background.into());
                style.border.color = theme.palette().text.scale_alpha(0.11);
                style.border.width = 1.0;
            }
            style
        })
        .on_press(TaskBoardMessage::SelectWorkDisplayMode(mode).into())
        .into()
    }))
    .spacing(3);
    container(tabs)
        .padding(3)
        .style(|theme| {
            container::Style::default()
                .background(theme.palette().text.scale_alpha(0.055))
                .border(iced::border::rounded(9))
        })
        .into()
}

fn setting<'a>(label: &'a str, control: impl Into<Element<'a, Message>>) -> Row<'a, Message> {
    row![text(label).size(13).width(Length::Fill).style(settings_muted_text_style), control.into(),]
        .spacing(8)
        .align_y(Alignment::Center)
}

#[derive(Clone, PartialEq)]
struct Choice<T> {
    value: T,
    label: String,
}

impl<T> fmt::Display for Choice<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.label)
    }
}

fn available_choice<T: Clone + PartialEq>(choices: &[Choice<T>], current: &T, fallback: T) -> T {
    if choices.iter().any(|choice| &choice.value == current) { current.clone() } else { fallback }
}

fn sort_with_properties<'a>(
    i18n: I18n,
    display: &'a WorkDisplay,
    properties: &[AgentSchedulerTaskPropertyDto],
) -> Element<'a, Message> {
    let mut choices = translated_choices(i18n, SORTS);
    choices.extend(
        properties
            .iter()
            .filter(|property| {
                !property.archived
                    && matches!(
                        property.kind,
                        AgentSchedulerTaskPropertyKind::Number
                            | AgentSchedulerTaskPropertyKind::Date
                    )
            })
            .map(|property| Choice {
                value: WorkSort::Property(property.id.clone()),
                label: property.name.clone(),
            }),
    );
    let current = available_choice(&choices, &display.sort, WorkSort::Created);
    select_choices(choices, &current, move |sort| change_sort(display, sort))
}

fn change_sort(display: &WorkDisplay, sort: WorkSort) -> Message {
    change(display, |options| {
        if sort == WorkSort::TaskType && options.sort != WorkSort::TaskType {
            options.ascending = true;
        }
        options.sort = sort;
    })
}

fn select<'a, T: Clone + PartialEq + 'static, const N: usize>(
    i18n: I18n,
    choices: [(T, &'static str); N],
    current: T,
    on_change: impl Fn(T) -> Message + 'a,
) -> Element<'a, Message> {
    let choices = translated_choices(i18n, choices);
    select_choices(choices, &current, on_change)
}

fn translated_choices<T>(
    i18n: I18n,
    choices: impl IntoIterator<Item = (T, &'static str)>,
) -> Vec<Choice<T>> {
    choices
        .into_iter()
        .map(|(value, label)| Choice { value, label: i18n.__(label).to_owned() })
        .collect()
}

fn select_choices<'a, T: Clone + PartialEq + 'static>(
    choices: Vec<Choice<T>>,
    current: &T,
    on_change: impl Fn(T) -> Message + 'a,
) -> Element<'a, Message> {
    let selected = choices.iter().find(|choice| &choice.value == current).cloned();
    settings_select(choices, selected, move |choice| on_change(choice.value))
        .width(145)
        .roomy_menu(true)
        .align_menu_right()
        .into()
}

fn column_options<'a>(app: &App, i18n: I18n, display: &'a WorkDisplay) -> Element<'a, Message> {
    let filtered = app.task_board.work_status_filtered();
    let workflow = app
        .task_board
        .task_board_settings
        .workflow()
        .unwrap_or_else(|| default_task_workflow().into());
    let columns = row(workflow.statuses.into_iter().filter_map(|definition| {
        if !definition.enabled || definition.role == StatusRole::Archived {
            return None;
        }
        let status = definition.status;
        let label = desktop_i18n::tasks::status_label(
            i18n,
            &definition.label,
            matches!(status, TaskStatus::Custom(_)),
        );
        let visible = !display.hidden_statuses.contains(&status);
        Some(chip(
            row![task_status_marker(status), text(label).size(12)]
                .spacing(5)
                .align_y(Alignment::Center)
                .into(),
            visible,
            (!filtered).then(|| {
                change(display, |options| {
                    if visible {
                        options.hidden_statuses.push(status);
                    } else {
                        options.hidden_statuses.retain(|hidden| *hidden != status);
                    }
                })
            }),
        ))
    }))
    .spacing(5)
    .wrap()
    .vertical_spacing(5);
    let mut content =
        column![text(i18n.__("列")).size(12).style(settings_muted_text_style), columns].spacing(6);
    if filtered && !app.task_board.work_view.has_status_filter() {
        content = content.push(
            text(i18n.__("清除状态筛选后才能显示或隐藏列。"))
                .size(12)
                .style(settings_muted_text_style),
        );
    }
    content.into()
}

fn card_options<'a>(
    app: &App,
    i18n: I18n,
    mode: TaskBoardViewMode,
    display: &'a WorkDisplay,
) -> Element<'a, Message> {
    let visible_fields = CARD_FIELDS.into_iter().filter(|(field, _)| match field {
        KanbanCardField::Description => mode != TaskBoardViewMode::List,
        KanbanCardField::StartDate => {
            matches!(mode, TaskBoardViewMode::List | TaskBoardViewMode::Swimlane)
        }
        KanbanCardField::Project | KanbanCardField::PullRequest => {
            mode == TaskBoardViewMode::Swimlane
        }
        _ => true,
    });
    let mut fields = row(visible_fields.map(|(field, label)| {
        let visible = display.card_fields.contains(&field);
        chip(
            text(i18n.__(label)).size(12).into(),
            visible,
            Some(change(display, |options| {
                if visible {
                    options.card_fields.retain(|selected| *selected != field);
                } else {
                    options.card_fields.push(field);
                }
            })),
        )
    }));
    if matches!(mode, TaskBoardViewMode::List | TaskBoardViewMode::Swimlane) {
        fields = fields.extend(
            app.task_board.task_properties.iter().filter(|property| !property.archived).map(
                |property| {
                    let visible = display.card_property_ids.contains(&property.id);
                    chip(
                        container(SingleLineLabel::new(property.name.clone(), 12.0).shrink())
                            .max_width(166)
                            .into(),
                        visible,
                        Some(change(display, |options| {
                            if visible {
                                options.card_property_ids.retain(|id| id != &property.id);
                            } else {
                                options.card_property_ids.push(property.id.clone());
                            }
                        })),
                    )
                },
            ),
        );
    }
    let fields = fields.spacing(5).wrap().vertical_spacing(5);
    column![text(i18n.__("卡片属性")).size(12).style(settings_muted_text_style), fields]
        .spacing(6)
        .into()
}

fn chip<'a>(
    label: Element<'a, Message>,
    selected: bool,
    message: Option<Message>,
) -> Element<'a, Message> {
    button(label)
        .padding([4, 7])
        .style(move |theme: &Theme, status| {
            let mut style = style::quiet_action(theme, status);
            let ink = theme.palette().text;
            if selected && style.background.is_none() {
                style.background = Some(ink.scale_alpha(0.09).into());
            }
            if status == button::Status::Disabled {
                style.text_color = ink.scale_alpha(0.48);
            }
            style.border = Border { color: ink.scale_alpha(0.13), width: 1.0, radius: 6.0.into() };
            style
        })
        .on_press_maybe(message)
        .into()
}

fn change(display: &WorkDisplay, update: impl FnOnce(&mut WorkDisplay)) -> Message {
    let mut display = display.clone();
    update(&mut display);
    TaskBoardMessage::ChangeWorkDisplay(display).into()
}

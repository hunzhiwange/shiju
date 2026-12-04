//! 任务看板视图模块，负责看板列、拖拽预览和整体页面组织。
//!
//! 本模块只负责视图组合与样式适配，不持有业务状态，也不扩大外部能力边界。

use iced::widget::{
    Space, button, checkbox, column, container, row, scrollable, svg, text, text_input, tooltip,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Theme};

use desktop_assets::assets::{self, Icon};
use desktop_ui_controls::overlays::PointBelowOverlay;
use desktop_ui_controls::right_click_area::RightClickArea;
use desktop_ui_controls::system_settings_common::{
    icon_svg, rounded_action_btn_style, settings_checkbox_style, settings_muted_text_style,
};
use desktop_ui_controls::tooltip::tooltip_dark_style;
use crate::message::TaskBoardMessage;
use crate::work_views::{KanbanCardField, KanbanGrouping, WorkDisplay};
use desktop_task_model::{StatusRole, Task, TaskStatus, TaskVersionField};
use std::collections::HashMap;
use vw_api_agent_scheduler::{AgentSchedulerTaskReleaseDto, AgentSchedulerTaskReleaseStatus};


use super::common::{
    auto_icon, button_style_danger, button_style_primary, button_style_secondary,
    button_style_success, provider_logo_handle,
};
/// Borrowed board data and the still separately owned selector/menu views.
pub struct BoardView<'a, M> {
    pub foreign_project_path: Option<&'a str>,
    pub task_visible: Option<std::rc::Rc<dyn Fn(&Task) -> bool + 'a>>,
    pub task_board_settings: &'a desktop_task_model::TaskBoardSettings,
    pub task_labels: &'a [vw_api_agent_scheduler::AgentSchedulerTaskLabelDto],
    pub task_releases: &'a [AgentSchedulerTaskReleaseDto],
    pub task_modules: &'a [vw_api_agent_scheduler::AgentSchedulerTaskModuleDto],
    pub task_board_tasks: &'a Vec<Task>,
    pub task_parent_ids: &'a HashMap<String, String>,
    pub task_board_selected_tasks: &'a std::collections::HashSet<String>,
    pub task_board_bulk_active_status: Option<TaskStatus>,
    pub task_board_bulk_priority_input: &'a String,
    pub task_board_bulk_acp_agent: &'a Option<String>,
    pub task_board_bulk_reasoning_effort: Option<vw_api_chat_identity::ReasoningEffortDto>,
    pub task_board_dragging: &'a Option<(String, TaskStatus)>,
    pub cursor_position: iced::Point,
    pub task_board_context_menu: &'a Option<(String, f32, f32)>,
    pub task_board_column_has_vertical_scrollbar: &'a std::collections::HashMap<TaskStatus, bool>,
    pub desktop_locale: config_ui::DesktopLocale,
    pub slots: BoardSlots<'a, M>,
}

impl<M> BoardView<'_, M> {
    fn task_open_message(&self, task: &Task) -> TaskBoardMessage {
        match self.foreign_project_path {
            Some(path) => TaskBoardMessage::OpenSidebarProjectTask {
                project_path: path.to_owned(),
                task_id: task.id.clone(),
            },
            None => TaskBoardMessage::EditTask(task.id.clone()),
        }
    }

    fn task_selectable(&self, task: &Task) -> bool {
        self.foreign_project_path.is_none() && crate::bulk::list_task_selectable(task)
    }
}

pub fn task_title(task: &Task) -> String {
    let mut chars = full_task_title(task).chars();
    let mut preview = chars.by_ref().take(140).collect::<String>();
    if chars.next().is_some() {
        preview.push('…');
    }
    preview
}

pub fn full_task_title(task: &Task) -> &str {
    task.description
        .lines()
        .chain(task.prompt.lines())
        .find(|line| !line.trim().is_empty())
        .map(str::trim)
        .unwrap_or(&task.id)
}

pub fn numbered_title(id: &str, title: &str) -> String {
    if title == id { id.to_owned() } else { format!("{id} {title}") }
}

pub fn task_title_color(task: &Task) -> Option<Color> {
    task.title_color.map(|[r, g, b]| Color::from_rgb8(r, g, b))
}

pub fn scheduled_at_label(value: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(value).map_or_else(
        |_| value.to_owned(),
        |date| date.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string(),
    )
}

fn schedule_marker<'a, M: 'a>(task: &Task, i18n: desktop_i18n::I18n) -> Option<Element<'a, M>> {
    let label = format!("{} · {}", i18n.__("定时触发"), scheduled_at_label(task.scheduled_at.as_deref()?));
    Some(iced::widget::tooltip(
        desktop_ui_controls::system_settings_common::icon_svg(Icon::Clock, 13.0),
        container(text(label).size(12)).padding(6)
            .style(desktop_ui_controls::system_settings_common::settings_panel_style),
        iced::widget::tooltip::Position::Top,
    ).into())
}

pub fn task_status_marker<'a, M: 'a>(status: TaskStatus) -> Element<'a, M> {
    let (accent, light) = task_status_tag_colors(status);
    container(Space::new().width(9).height(9))
        .style(move |theme: &Theme| {
            let color = if desktop_ui_controls::system_settings_common::theme::is_dark_theme(theme) {
                light
            } else {
                accent
            };
            container::Style {
                background: Some(color.into()),
                border: Border { radius: 4.5.into(), ..Default::default() },
                ..Default::default()
            }
        })
        .into()
}
#[derive(Clone)]
pub struct BoardSlots<'a, M> {
    pub model: std::rc::Rc<dyn Fn() -> Element<'a, M> + 'a>,
    pub agent: std::rc::Rc<dyn Fn() -> Element<'a, M> + 'a>,
    pub executor: std::rc::Rc<dyn Fn() -> Element<'a, M> + 'a>,
    pub reasoning_effort: std::rc::Rc<dyn Fn() -> Option<Element<'a, M>> + 'a>,
    pub bulk_catalog: std::rc::Rc<dyn Fn(TaskStatus) -> Element<'a, M> + 'a>,
    pub list_bulk_toolbar: std::rc::Rc<dyn Fn(&[&'a Task]) -> Element<'a, M> + 'a>,
    pub list_cell_editor: Option<std::rc::Rc<ListCellEditor<'a, M>>>,
    pub table_column_picker: Option<std::rc::Rc<dyn Fn(Option<&str>) -> Element<'a, M> + 'a>>,
    pub context_menu: std::rc::Rc<dyn Fn(Task) -> Element<'a, M> + 'a>,
}

pub type ListCellEditor<'a, M> =
    dyn Fn(&'a Task, crate::bulk::ListBulkPicker, Element<'a, M>, Length) -> Element<'a, M> + 'a;
mod card_properties;
mod display;
pub use card_properties::{
    task_property_option_label, task_property_selected_label, task_property_value_label,
};
pub use display::{
    DisplayView, build_work_display, detailed_tasks, gantt_body_scroll_id, gantt_header_scroll_id,
};

const CARD_CONTENT_PREVIEW_MAX_CHARS: usize = 180;
const TASK_BOARD_SCROLLBAR_WIDTH: f32 = 4.0;
const TASK_BOARD_SCROLLBAR_GUTTER: f32 = 7.0;

#[derive(Debug, Clone, PartialEq, Eq)]
struct KanbanColumn {
    status: TaskStatus,
    label: String,
}

fn now_ms() -> u64 {
    runtime_time::now_ms()
}

fn format_duration_ms(duration_ms: u64) -> String {
    let secs = (duration_ms / 1000) as i64;
    let value = display_format::format_duration(secs);
    if value.is_empty() { "0s".to_string() } else { value }
}

fn running_dots(now_ms: u64) -> &'static str {
    match ((now_ms / 1000) % 3) as u8 {
        0 => "·",
        1 => "··",
        _ => "···",
    }
}

fn task_card_preview(task: &Task) -> String {
    let content =
        if task.prompt.trim().is_empty() { "（无内容）" } else { task.prompt.as_str() };
    let normalized = content.replace(['\n', '\r'], " ");
    let compact = normalized.split_whitespace().collect::<Vec<_>>().join(" ");
    let total = compact.chars().count();
    if total <= CARD_CONTENT_PREVIEW_MAX_CHARS {
        compact
    } else {
        let mut text = compact.chars().take(CARD_CONTENT_PREVIEW_MAX_CHARS).collect::<String>();
        text.push('…');
        text
    }
}

fn task_status_tag_colors(status: TaskStatus) -> (Color, Color) {
    match status {
        TaskStatus::Pool => (Color::from_rgb8(107, 114, 128), Color::from_rgb8(243, 244, 246)),
        TaskStatus::Pending => (Color::from_rgb8(37, 99, 235), Color::from_rgb8(219, 234, 254)),
        TaskStatus::Running => (Color::from_rgb8(147, 51, 234), Color::from_rgb8(243, 232, 255)),
        TaskStatus::Failed => (Color::from_rgb8(220, 38, 38), Color::from_rgb8(254, 226, 226)),
        TaskStatus::Paused => (Color::from_rgb8(202, 138, 4), Color::from_rgb8(254, 249, 195)),
        TaskStatus::CodeComplete => {
            (Color::from_rgb8(5, 150, 105), Color::from_rgb8(209, 250, 229))
        }
        TaskStatus::PrSubmitted => (Color::from_rgb8(8, 145, 178), Color::from_rgb8(207, 250, 254)),
        TaskStatus::Completed => (Color::from_rgb8(22, 163, 74), Color::from_rgb8(220, 252, 231)),
        TaskStatus::Archived => (Color::from_rgb8(100, 116, 139), Color::from_rgb8(241, 245, 249)),
        // 自定义状态暂用中性灰，待工作流迁移任务接管自定义列样式。
        TaskStatus::Custom(_) => (Color::from_rgb8(107, 114, 128), Color::from_rgb8(243, 244, 246)),
    }
}

fn bulk_actions_supported(status: TaskStatus) -> bool {
    status != TaskStatus::Archived
}

fn sort_task_cards(tasks: &mut [&Task]) {
    tasks.sort_by(|a, b| {
        b.created_at_ms
            .cmp(&a.created_at_ms)
            .then_with(|| b.priority.cmp(&a.priority))
            .then_with(|| a.order.cmp(&b.order))
            .then_with(|| a.id.cmp(&b.id))
    });
}

fn kanban_columns<M: Clone + From<TaskBoardMessage>>(
    app: &BoardView<'_, M>,
    tasks: &[&Task],
) -> Vec<KanbanColumn> {
    app.task_board_settings.workflow()
        .unwrap_or_else(|| desktop_task_model::workflow::default_task_workflow().into())
        .statuses.into_iter()
        .filter(|definition| {
            definition.enabled
                && (definition.role != desktop_task_model::workflow::StatusRole::Archived
                    || tasks.iter().any(|task| task.status == definition.status))
        })
        .map(|definition| KanbanColumn { status: definition.status, label: definition.label })
        .collect()
}

fn columns_with_archived<M: Clone + From<TaskBoardMessage>>(
    app: &BoardView<'_, M>,
    tasks: &[&Task],
) -> Vec<KanbanColumn> {
    let mut columns = kanban_columns(app, tasks);
    for task in tasks.iter().filter(|task| task.archived) {
        if !columns.iter().any(|column| column.status == task.status) {
            columns.push(KanbanColumn {
                status: task.status,
                label: task_status_label(app, task.status),
            });
        }
    }
    columns
}

fn task_status_label<M: Clone + From<TaskBoardMessage>>(app: &BoardView<'_, M>, status: TaskStatus) -> String {
    {
        let source = app.task_board_settings.workflow()
            .and_then(|workflow| workflow.status_definition(status).map(|definition| definition.label.clone()))
            .unwrap_or_else(|| status.label().to_string());
        if matches!(status, TaskStatus::Custom(_)) {
            source
        } else {
            desktop_i18n::I18n::new(app.desktop_locale).__(&source).to_owned()
        }
    }
}

/// 构建对应界面片段。
///
/// # 参数
/// - `app`: 当前视图构建所需的状态、配置或消息。
///
/// # 返回
/// 返回可直接嵌入父级视图的 Iced 控件或样式闭包。
///
/// # 错误
/// 此函数不返回 `Result`；不可用状态会通过空视图、禁用控件或回退文案表达。
pub fn build_kanban_board<'a, M: Clone + From<TaskBoardMessage> + 'a>(app: &BoardView<'a, M>) -> Element<'a, M> {
    kanban_board(app, None, false, true, &WorkDisplay::default(), None)
}

fn kanban_board<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    app: &BoardView<'a, M>,
    sorted_tasks: Option<&[&'a Task]>,
    hide_empty: bool,
    allow_reorder: bool,
    display: &WorkDisplay,
    // The standalone board still uses the column-local controls.
    shared_bulk_pending: Option<bool>,
) -> Element<'a, M> {
    let now_ms = now_ms();
    let mut columns = row![].spacing(12).height(Length::Fill);
    let mut has_columns = false;
    let mut selected_tasks = Vec::new();
    let unsorted_tasks;
    let column_members = match sorted_tasks {
        Some(tasks) => tasks,
        None => {
            unsorted_tasks = app
                .task_board_tasks
                .iter()
                .filter(|task| {
                    !task.deleted
                        && !task.archived
                        && app.task_visible.as_ref().is_none_or(|visible| visible(task))
                })
                .collect::<Vec<_>>();
            &unsorted_tasks
        }
    };
    for column in columns_with_archived(app, column_members) {
        if display.hidden_statuses.contains(&column.status) {
            continue;
        }
        let tasks = column_tasks(app, column.status, sorted_tasks);
        if !hide_empty || !tasks.is_empty() || app.task_board_dragging.is_some() {
            has_columns = true;
            let selection = shared_bulk_pending.filter(|_| app.foreign_project_path.is_none()).map(|pending| {
                (
                    display::list_bulk::group_checkbox(app, &tasks, &mut selected_tasks, pending),
                    pending,
                )
            });
            columns = columns.push(status_column(
                app,
                column.status,
                tasks,
                now_ms,
                allow_reorder,
                display,
                selection,
            ));
        }
    }
    let board = if has_columns {
        scrollable(columns)
            .direction(scrollable::Direction::Horizontal(display::scrollbar()))
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else {
        display::empty(app.desktop_locale)
    };
    match shared_bulk_pending {
        Some(pending) => display::list_bulk::with_toolbar(app, board, &selected_tasks, pending),
        None => board,
    }
}

fn column_tasks<'a, M>(
    app: &BoardView<'a, M>,
    status: TaskStatus,
    sorted_tasks: Option<&[&'a Task]>,
) -> Vec<&'a Task> {
    if let Some(tasks) = sorted_tasks {
        return tasks.iter().copied().filter(|task| task.status == status).collect();
    }
    let mut tasks = app.task_board_tasks.iter()
        .filter(|t| t.status == status && !t.deleted && !t.archived && app.task_visible.as_ref().is_none_or(|visible| visible(t)))
        .collect::<Vec<_>>();
    sort_task_cards(&mut tasks);
    tasks
}

#[cfg(test)]
fn build_status_column<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    app: &BoardView<'a, M>, status: TaskStatus, now_ms: u64,
) -> Element<'a, M> {
    status_column(app, status, column_tasks(app, status, None), now_ms, true, &WorkDisplay::default(), None)
}

fn legacy_status_header<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    app: &BoardView<'a, M>,
    status: TaskStatus,
    tasks: &[&Task],
) -> Element<'a, M> {
    let i18n = desktop_i18n::I18n::new(app.desktop_locale);
    let selected = || tasks.iter().filter(|task| app.task_board_selected_tasks.contains(&task.id));
    let selected_count = selected().count();
    let editable_selection = bulk_actions_supported(status) && selected().any(|task| !task.archived);
    let bulk_mode_active = app.task_board_bulk_active_status == Some(status);

    let bulk_toggle_button = tooltip(
        button(
            icon_svg(Icon::CheckSquare, 14.0).style(move |theme: &Theme, _| svg::Style {
                color: Some(
                    theme.palette().text.scale_alpha(if bulk_mode_active { 1.0 } else { 0.72 }),
                ),
            }),
        )
        .padding(6)
        .style(move |theme, status| {
            let mut style = rounded_action_btn_style(theme, status);
            let ink = theme.palette().text;
            style.background = match status {
                button::Status::Pressed => Some(ink.scale_alpha(0.16).into()),
                button::Status::Hovered => Some(ink.scale_alpha(0.10).into()),
                _ if bulk_mode_active => Some(ink.scale_alpha(0.08).into()),
                _ => None,
            };
            style.border = iced::border::rounded(6);
            style
        })
        .on_press(M::from(TaskBoardMessage::ToggleBulkSelectionMode(status))),
        text(i18n.__("多选")).size(12),
        tooltip::Position::Bottom,
    )
    .gap(5)
    .padding(7)
    .style(tooltip_dark_style);

    let header_top = row![
        display::status_heading(status, task_status_label(app, status), tasks.len()),
        Space::new().width(Length::Fill),
        bulk_toggle_button,
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut header = column![header_top].spacing(0).width(Length::Fill);

    if bulk_mode_active {
        let selected_summary = container(
            text(i18n
                .format("已选 %u", &[(selected_count).into()])
                .expect("valid task display template"))
            .size(11),
        )
        .padding([3, 7])
        .style(|theme: &Theme| container::Style {
            background: Some(theme.palette().text.scale_alpha(0.09).into()),
            border: iced::border::rounded(5),
            ..Default::default()
        });
        let selection_actions = row![
            selected_summary,
            Space::new().width(Length::Fill),
            button(text(i18n.__("全选")).size(11))
                .padding([4, 7])
                .style(rounded_action_btn_style)
                .on_press(M::from(TaskBoardMessage::SelectAllTasksInStatus(status))),
            button(text(i18n.__("反选")).size(11))
                .padding([4, 7])
                .style(rounded_action_btn_style)
                .on_press(M::from(TaskBoardMessage::InvertTaskSelectionInStatus(status))),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        header = header.push(Space::new().height(6.0)).push(
            container(selection_actions)
                .width(Length::Fill)
                .padding(4)
                .style(|theme: &Theme| container::Style {
                    background: Some(theme.palette().text.scale_alpha(0.035).into()),
                    border: iced::border::rounded(7),
                    ..Default::default()
                }),
        );
    }

    if bulk_mode_active && selected_count > 0 && !editable_selection {
        header = header.push(Space::new().height(6.0)).push((app.slots.bulk_catalog)(status));
    } else if bulk_mode_active && selected_count > 0 {
        let priority_actions = row![
            text_input(
                desktop_i18n::I18n::new(app.desktop_locale).__("优先级"),
                app.task_board_bulk_priority_input.as_str()
            )
            .on_input(|value| M::from(TaskBoardMessage::UpdateBulkPriorityInput(value)))
            .padding([5, 8])
            .size(11),
            button(text(desktop_i18n::I18n::new(app.desktop_locale).__("应用")).size(10))
                .padding([5, 8])
                .style(button_style_success)
                .on_press(M::from(TaskBoardMessage::BulkSetPriorityInStatus(status))),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let model_actions = column![
            (app.slots.model)(),
            row![
                button(text(desktop_i18n::I18n::new(app.desktop_locale).__("应用")).size(10))
                    .padding([5, 8])
                    .style(button_style_success)
                    .on_press(M::from(TaskBoardMessage::BulkSetModelInStatus(status))),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
        ]
        .spacing(6);

        let agent_actions = column![
            (app.slots.agent)(),
            row![
                button(text(desktop_i18n::I18n::new(app.desktop_locale).__("应用")).size(10))
                    .padding([5, 8])
                    .style(button_style_success)
                    .on_press(M::from(TaskBoardMessage::BulkSetAgentInStatus(status))),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
        ]
        .spacing(6);

        let executor_rows = column![
            (app.slots.executor)(),
            row![
                button(text(desktop_i18n::I18n::new(app.desktop_locale).__("应用")).size(10))
                    .padding([5, 8])
                    .style(button_style_success)
                    .on_press(M::from(TaskBoardMessage::BulkSetExecutorInStatus {
                        status,
                        executor: (*app.task_board_bulk_acp_agent).clone(),
                    })),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
        ]
        .spacing(6)
        .width(Length::Fill);

        let reasoning_effort_rows = (app.slots.reasoning_effort)().map(|selector| {
            column![
                selector,
                row![
                    button(
                        text(desktop_i18n::I18n::new(app.desktop_locale).__("应用")).size(10)
                    )
                    .padding([5, 8])
                    .style(button_style_success)
                    .on_press(M::from(
                        TaskBoardMessage::BulkSetReasoningEffortInStatus {
                            status,
                            reasoning_effort: app.task_board_bulk_reasoning_effort,
                        }
                    )),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
            ]
            .spacing(6)
            .width(Length::Fill)
        });
        header = header
            .push(Space::new().height(8.0))
            .push(text(desktop_i18n::I18n::new(app.desktop_locale).__("批量优先级")).size(10))
            .push(Space::new().height(4.0))
            .push(priority_actions)
            .push(Space::new().height(6.0))
            .push(text(desktop_i18n::I18n::new(app.desktop_locale).__("批量模型")).size(10))
            .push(Space::new().height(4.0))
            .push(model_actions)
            .push(Space::new().height(6.0))
            .push(text(desktop_i18n::I18n::new(app.desktop_locale).__("批量代理")).size(10))
            .push(Space::new().height(4.0))
            .push(agent_actions)
            .push(Space::new().height(6.0))
            .push(
                text(
                    desktop_i18n::I18n::new(app.desktop_locale)
                        .__("批量 ACP 智能体")
                        .to_owned(),
                )
                .size(10),
            )
            .push(Space::new().height(4.0))
            .push(executor_rows)
            .push(Space::new().height(6.0))
            .push(text(desktop_i18n::I18n::new(app.desktop_locale).__("批量推理强度")).size(10))
            .push(Space::new().height(4.0))
            .extend(reasoning_effort_rows.map(Into::into))
            .push(Space::new().height(6.0));

        if status == TaskStatus::PrSubmitted {
            let merge_row = row![
                button(
                    text(desktop_i18n::I18n::new(app.desktop_locale).__("批量合并")).size(10)
                )
                .padding([5, 8])
                .style(button_style_success)
                .on_press(M::from(TaskBoardMessage::BulkMergeTasksInStatus(status))),
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            header = header
                .push(
                    text(
                        desktop_i18n::I18n::new(app.desktop_locale)
                            .__("手动合并队列")
                            .to_owned(),
                    )
                    .size(10),
                )
                .push(Space::new().height(4.0))
                .push(merge_row)
                .push(Space::new().height(6.0));
        }

        let action_row = row![
            button(text(desktop_i18n::I18n::new(app.desktop_locale).__("批量归档")).size(10))
                .padding([4, 8])
                .style(button_style_primary)
                .on_press(M::from(TaskBoardMessage::BulkArchiveTasksInStatus(status))),
            button(text(desktop_i18n::I18n::new(app.desktop_locale).__("批量删除")).size(10))
                .padding([4, 8])
                .style(button_style_danger)
                .on_press(M::from(TaskBoardMessage::BulkDeleteTasksInStatus(status))),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        header = header.push(Space::new().height(6.0)).push(action_row);
        header = header.push(Space::new().height(6.0)).push((app.slots.bulk_catalog)(status));

        let move_targets = kanban_columns(app, &[]).into_iter()
            .map(|column| column.status)
            .filter(|candidate| *candidate != status)
            .collect::<Vec<_>>();
        let mut move_rows = column![].spacing(6).width(Length::Fill);
        for chunk in move_targets.chunks(2) {
            let mut move_row = row![].spacing(6).width(Length::Fill);
            for target in chunk {
                move_row = move_row.push(
                    button(
                        text(
                            desktop_i18n::I18n::new(app.desktop_locale)
                                .format("移到%s", &[(task_status_label(app, *target)).into()])
                                .expect("valid task display template"),
                        )
                        .size(10),
                    )
                    .padding([4, 6])
                    .style(button_style_secondary)
                    .on_press(M::from(
                        TaskBoardMessage::BulkMoveTasksInStatus {
                            from_status: status,
                            to_status: *target,
                        },
                    )),
                );
            }
            move_rows = move_rows.push(move_row);
        }
        header = header
            .push(Space::new().height(6.0))
            .push(
                text(desktop_i18n::I18n::new(app.desktop_locale).__("批量移动"))
                    .size(10)
                    .style(|theme: &Theme| iced::widget::text::Style {
                        color: Some(
                            theme.extended_palette().background.base.text.scale_alpha(0.68),
                        ),
                    }),
            )
            .push(Space::new().height(4.0))
            .push(move_rows);
    } else if bulk_mode_active && status != TaskStatus::Archived {
        header = header.push(Space::new().height(8.0)).push(
            text(
                desktop_i18n::I18n::new(app.desktop_locale)
                    .__("勾选任务后可批量设置模型、优先级和 ACP 智能体")
                    .to_owned(),
            )
            .size(10)
            .style(|theme: &Theme| iced::widget::text::Style {
                color: Some(theme.extended_palette().background.base.text.scale_alpha(0.68)),
            }),
        );
    }

    header.into()
}

fn status_column<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    app: &BoardView<'a, M>,
    status: TaskStatus,
    tasks: Vec<&'a Task>,
    now_ms: u64,
    allow_reorder: bool,
    display: &WorkDisplay,
    selection: Option<(Element<'a, M>, bool)>,
) -> Element<'a, M> {
    let (header, shared_bulk_pending) = match selection {
        Some((selection, pending)) => (
            row![
                selection,
                display::status_heading(status, task_status_label(app, status), tasks.len()),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into(),
            Some(pending),
        ),
        None if app.foreign_project_path.is_some() => (
            display::status_heading(status, task_status_label(app, status), tasks.len()),
            None,
        ),
        None => (legacy_status_header(app, status, &tasks), None),
    };

    let mut tasks_col = column![].spacing(0);

    let dragging_task_id =
        app.task_board_dragging.as_ref().map(|(id, _): &(String, TaskStatus)| id.as_str());
    let cursor_position = app.cursor_position;
    let context_menu = (*app.task_board_context_menu).clone();
    let is_dragging_active = app.task_board_dragging.is_some();
    if tasks.is_empty() {
        tasks_col = tasks_col.push(container(text(
            desktop_i18n::I18n::new(app.desktop_locale).__("无任务"),
        ).size(12).style(desktop_ui_controls::system_settings_common::settings_muted_text_style))
            .center_x(Length::Fill)
            .padding([18, 0]));
    }
    let allow_insert = status != TaskStatus::Archived && is_dragging_active && allow_reorder;
    let mut insert_index = 0usize;
    tasks_col = tasks_col.push(build_drop_slot(status, insert_index, allow_insert));
    for task in &tasks {
        let is_dragging = dragging_task_id == Some(task.id.as_str());
        let card = build_task_card(
            app,
            task,
            status,
            is_dragging,
            is_dragging_active,
            cursor_position,
            context_menu.clone(),
            now_ms,
            display,
            shared_bulk_pending,
        );
        tasks_col = tasks_col.push(card);
        if !task.archived {
            insert_index = insert_index.saturating_add(1);
            tasks_col = tasks_col.push(build_drop_slot(status, insert_index, allow_insert));
        }
    }

    let right_inset =
        if app.task_board_column_has_vertical_scrollbar.get(&status).copied().unwrap_or(false) {
            TASK_BOARD_SCROLLBAR_GUTTER
        } else {
            0.0
        };
    let content = container(
        column![header, Space::new().height(10.0), tasks_col].spacing(0).width(Length::Fill),
    )
    .width(Length::Fill)
    .padding(iced::Padding { top: 0.0, right: right_inset, bottom: 0.0, left: 0.0 });

    let is_drop_target = status != TaskStatus::Archived && app.task_board_dragging.as_ref()
        .is_some_and(|(_, source)| allow_reorder || *source != status);

    let mut list = scrollable(content)
        .direction(iced::widget::scrollable::Direction::Vertical(
            iced::widget::scrollable::Scrollbar::new()
                .width(TASK_BOARD_SCROLLBAR_WIDTH)
                .scroller_width(TASK_BOARD_SCROLLBAR_WIDTH),
        ))
        .width(Length::Fill)
        .height(Length::Fill);
    if app.foreign_project_path.is_none() {
        list = list.on_scroll(move |viewport| {
            M::from(TaskBoardMessage::ColumnScrollChanged {
                status,
                has_vertical_scrollbar: viewport.content_bounds().height > viewport.bounds().height,
            })
        });
    }
    let col_container = container(list)
        .width(Length::Fixed(240.0))
        .height(Length::Fill)
        .padding(12)
        .style(move |theme| display::well_style(theme, is_drop_target));

    let mouse_area = iced::widget::mouse_area(col_container);

    if is_drop_target {
        mouse_area
            .on_release(M::from(TaskBoardMessage::DropOnStatus {
                to_status: status,
                insert_index: None,
            }))
            .into()
    } else {
        mouse_area.into()
    }
}

fn build_drop_slot<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    status: TaskStatus,
    insert_index: usize,
    is_dragging_active: bool,
) -> Element<'a, M> {
    let slot = container(Space::new().height(8.0)).width(Length::Fill);
    let mouse_area = iced::widget::mouse_area(slot);
    if is_dragging_active {
        mouse_area
            .on_release(M::from(TaskBoardMessage::DropOnStatus {
                to_status: status,
                insert_index: Some(insert_index),
            }))
            .into()
    } else {
        mouse_area.into()
    }
}

pub fn release_status_label(status: AgentSchedulerTaskReleaseStatus) -> &'static str {
    match status {
        AgentSchedulerTaskReleaseStatus::Unreleased => "未发布",
        AgentSchedulerTaskReleaseStatus::Released => "已发布",
    }
}

pub fn release_tabs<'a, M: Clone + 'a>(
    i18n: desktop_i18n::I18n,
    field: TaskVersionField,
    active: AgentSchedulerTaskReleaseStatus,
    on_pick: impl Fn(AgentSchedulerTaskReleaseStatus) -> M,
) -> iced::widget::Row<'a, M> {
    use desktop_ui_controls::system_settings_common::styles::settings_segment_button_style;
    use AgentSchedulerTaskReleaseStatus::{Released, Unreleased};

    let statuses = match field {
        TaskVersionField::Affected => [Released, Unreleased],
        TaskVersionField::Release => [Unreleased, Released],
    };
    row(statuses.into_iter().map(|status| {
        button(text(i18n.__(release_status_label(status))).size(12))
            .padding([5, 8])
            .style(move |theme, appearance| settings_segment_button_style(theme, appearance, active == status))
            .on_press(on_pick(status))
            .into()
    })).spacing(4)
}

pub fn task_flag_badge<'a, M: 'a>(
    i18n: desktop_i18n::I18n,
    flag: crate::work_views::TaskFlag,
    task: &Task,
) -> Element<'a, M> {
    container(text(i18n.__(flag.value(task).label())).size(11).wrapping(text::Wrapping::None))
        .padding([2, 6])
        .style(|theme: &Theme| container::Style {
            background: Some(theme.palette().text.scale_alpha(0.07).into()),
            border: Border { radius: 6.0.into(), ..Default::default() },
            ..Default::default()
        })
        .into()
}

pub fn task_priority_badge<'a, M: 'a>(
    i18n: desktop_i18n::I18n,
    priority: u32,
) -> Element<'a, M> {
    use crate::work_views::WorkPriorityLevel as Level;

    let level = Level::for_priority(priority);
    let accent = match level {
        Level::None => None,
        Level::Urgent => Some(Color::from_rgb8(218, 59, 65)),
        Level::High => Some(Color::from_rgb8(201, 95, 16)),
        Level::Medium => Some(Color::from_rgb8(161, 111, 8)),
        Level::Low => Some(Color::from_rgb8(49, 112, 183)),
    };
    let marker: Element<'a, M> = match level {
        Level::None => text("−").size(13).into(),
        Level::Urgent => text("!").size(13).font(iced::Font {
            weight: iced::font::Weight::Bold,
            ..iced::Font::DEFAULT
        }).into(),
        _ => icon_svg(Icon::BarChartFill, 12.0)
            .style(move |theme, _| iced::widget::svg::Style {
                color: accent.map(|color| priority_accent(theme, color)),
            })
            .into(),
    };
    container(row![
        container(marker).center_x(13),
        text(i18n.__(level.label())).size(12).wrapping(text::Wrapping::None),
    ].spacing(4).align_y(Alignment::Center))
    .padding([2, 5])
    .style(move |theme: &Theme| {
        let color = accent.map_or(theme.palette().text, |color| priority_accent(theme, color));
        container::Style {
            background: Some(color.scale_alpha(if accent.is_some() { 0.13 } else { 0.07 }).into()),
            text_color: Some(color),
            border: iced::border::rounded(4),
            ..Default::default()
        }
    })
    .into()
}

fn priority_accent(theme: &Theme, color: Color) -> Color {
    if desktop_ui_controls::system_settings_common::theme::is_dark_theme(theme) {
        Color::from_rgb(color.r * 0.65 + 0.35, color.g * 0.65 + 0.35, color.b * 0.65 + 0.35)
    } else {
        color
    }
}

pub fn task_label_badge<'a, M: 'a>(
    label: &'a vw_api_agent_scheduler::AgentSchedulerTaskLabelDto,
) -> Element<'a, M> {
    let rgb = label.color.strip_prefix('#')
        .and_then(|value| u32::from_str_radix(value, 16).ok());
    let accent = rgb.map(|rgb| Color::from_rgb8(
        (rgb >> 16) as u8,
        (rgb >> 8) as u8,
        rgb as u8,
    ));
    container(text(&label.name).size(11))
        .padding([2, 6])
        .style(move |theme: &Theme| {
            let accent = accent.unwrap_or(theme.palette().primary);
            container::Style {
                background: Some(accent.scale_alpha(0.16).into()),
                border: Border {
                    color: accent,
                    width: 1.0,
                    radius: 6.0.into(),
                },
                text_color: Some(theme.palette().text),
                ..Default::default()
            }
        })
        .into()
}

fn build_task_card<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    app: &BoardView<'a, M>,
    task: &'a Task,
    status: TaskStatus,
    is_dragging: bool,
    is_dragging_active: bool,
    cursor_position: iced::Point,
    context_menu: Option<(String, f32, f32)>,
    now_ms: u64,
    display: &WorkDisplay,
    shared_bulk_pending: Option<bool>,
) -> Element<'a, M> {
    task_card(
        app,
        task,
        status,
        is_dragging,
        is_dragging_active,
        cursor_position,
        context_menu,
        now_ms,
        display,
        Vec::new(),
        shared_bulk_pending,
    )
}

struct SwimlaneCardContext<'a> {
    project_label: Option<&'a str>,
    task_properties: &'a [vw_api_agent_scheduler::AgentSchedulerTaskPropertyDto],
}

fn build_swimlane_card<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    app: &BoardView<'a, M>,
    task: &'a Task,
    status: TaskStatus,
    is_dragging: bool,
    is_dragging_active: bool,
    cursor_position: iced::Point,
    context_menu: Option<(String, f32, f32)>,
    now_ms: u64,
    display: &WorkDisplay,
    context: &SwimlaneCardContext<'_>,
) -> Element<'a, M> {
    let i18n = desktop_i18n::I18n::new(app.desktop_locale);
    let fields = card_properties::swimlane_fields(task, display, context, i18n);
    task_card(
        app,
        task,
        status,
        is_dragging,
        is_dragging_active,
        cursor_position,
        context_menu,
        now_ms,
        display,
        fields,
        None,
    )
}

fn task_card<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    app: &BoardView<'a, M>,
    task: &'a Task,
    status: TaskStatus,
    is_dragging: bool,
    is_dragging_active: bool,
    cursor_position: iced::Point,
    context_menu: Option<(String, f32, f32)>,
    now_ms: u64,
    display: &WorkDisplay,
    additional_fields: Vec<Element<'a, M>>,
    shared_bulk_pending: Option<bool>,
) -> Element<'a, M> {
    let selectable = app.task_selectable(task);
    let is_selected = app.task_board_selected_tasks.contains(&task.id)
        && (shared_bulk_pending.is_none() || selectable);
    let bulk_mode_active = app.task_board_bulk_active_status == Some(status);
    let i18n = desktop_i18n::I18n::new(app.desktop_locale);
    let show = |field| display.card_fields.contains(&field);
    let (status_color, status_bg_color) = task_status_tag_colors(task.status);
    let status_text = if task.status == TaskStatus::Running {
        format!("{} {}", task_status_label(app, task.status), running_dots(now_ms))
    } else {
        task_status_label(app, task.status)
    };
    let status_badge =
        container(text(status_text).size(9)).padding([1, 6]).style(move |_theme: &Theme| {
            container::Style {
                background: Some(Background::Color(status_bg_color)),
                border: Border { radius: 999.0.into(), ..Default::default() },
                text_color: Some(status_color),
                ..Default::default()
            }
        });
    let task_id_text = text(&task.id).size(9).style(|theme: &Theme| iced::widget::text::Style {
        color: Some(theme.extended_palette().background.base.text),
    });
    let selection_section: Element<'a, M> = if let Some(pending) = shared_bulk_pending.filter(|_| app.foreign_project_path.is_none()) {
        display::list_bulk::selection_checkbox(
            i18n,
            selectable.then(|| task.id.clone()).into_iter().collect(),
            usize::from(is_selected),
            pending,
            false,
        )
    } else if bulk_mode_active {
        checkbox(is_selected)
            .size(16)
            .style(task_selection_checkbox_style)
            .on_toggle({
                let task_id = task.id.clone();
                move |selected| {
                    M::from(TaskBoardMessage::ToggleTaskSelection {
                        task_id: task_id.clone(),
                        selected,
                    })
                }
            })
            .into()
    } else {
        Space::new().width(Length::Shrink).into()
    };
    let mut header_row = row![
        row![
            selection_section,
            task_id_text,
            crate::task_type::marker(i18n, task.task_type),
            status_badge,
        ]
        .spacing(6)
        .align_y(Alignment::Center),
        Space::new().width(Length::Fill),
    ]
    .spacing(4)
    .align_y(Alignment::Center);
    if show(KanbanCardField::Priority) {
        let color = if task.priority <= 100 {
            Color::from_rgb8(239, 68, 68)
        } else if task.priority <= 500 {
            Color::from_rgb8(245, 158, 11)
        } else {
            Color::from_rgb8(107, 114, 128)
        };
        header_row = header_row.push(
            container(text(format!("P{}", task.priority)).size(9))
                .padding([1, 4])
                .style(move |_theme: &Theme| container::Style {
                    background: Some(Background::Color(color.scale_alpha(0.2))),
                    border: Border { radius: 4.0.into(), ..Default::default() },
                    text_color: Some(color),
                    ..Default::default()
                }),
        );
    }

    let title = task_title(task);
    let summary = (show(KanbanCardField::Description) && !task.prompt.trim().is_empty())
        .then(|| task_card_preview(task))
        .filter(|summary| summary != &title);
    let title_text = text(title)
        .size(13)
        .font(iced::Font { weight: iced::font::Weight::Semibold, ..iced::Font::DEFAULT })
        .color_maybe(task_title_color(task))
        .wrapping(text::Wrapping::WordOrGlyph);
    let title_row = row![container(title_text).width(Length::Fill)]
        .extend(schedule_marker(task, i18n))
        .spacing(5)
        .width(Length::Fill);

    let auto_model = task.model == "auto";
    let model_icon_svg = if task.model == desktop_task_model::TASK_MODEL_ACP_NATIVE {
        svg::Svg::<iced::Theme>::new(assets::get_icon(Icon::Hexagon))
            .width(14)
            .height(14)
            .style(|theme: &Theme, _| svg::Style { color: Some(theme.palette().text) })
    } else if auto_model {
        svg::Svg::<iced::Theme>::new(auto_icon())
            .width(Length::Fixed(14.0))
            .height(Length::Fixed(14.0))
            .style(|theme: &Theme, _| svg::Style { color: Some(theme.palette().text) })
    } else {
        let provider_id = if task.model.contains('/') {
            task.model.split('/').next().unwrap_or("agent").to_string()
        } else {
            "agent".to_string()
        };
        svg::Svg::<iced::Theme>::new(provider_logo_handle(&provider_id))
            .width(Length::Fixed(14.0))
            .height(Length::Fixed(14.0))
            .style(|theme: &Theme, _| svg::Style { color: Some(theme.palette().text) })
    };

    let model_row = row![
        model_icon_svg,
        text(crate::model_selector::model_display_label(i18n, &task.model)).size(10).style(|theme: &Theme| iced::widget::text::Style {
            color: Some(theme.extended_palette().background.base.text)
        }),
    ]
    .spacing(4)
    .align_y(Alignment::Center);

    let mut content_col = column![
        header_row,
        Space::new().height(4.0),
        title_row,
    ]
    .spacing(2)
    .width(Length::Fill);

    if let Some(summary) = summary {
        content_col = content_col.push(
            text(summary)
                .size(11)
                .wrapping(text::Wrapping::WordOrGlyph)
                .style(settings_muted_text_style),
        );
    }
    content_col = content_col.push(Space::new().height(6.0)).push(model_row);
    if show(KanbanCardField::Assignee) && !task.assignee.trim().is_empty() {
        content_col =
            content_col.push(card_field_value(Icon::Person, task.assignee.trim().to_owned()));
    }
    if show(KanbanCardField::DueDate)
        && let Some(due) = task.due_date.as_deref().map(str::trim).filter(|due| !due.is_empty())
    {
        content_col = content_col.push(card_field_value(Icon::Calendar, due.to_owned()));
    }
    if show(KanbanCardField::SubtaskProgress)
        && let Some((done, total)) = subtask_progress(app, &task.id)
    {
        let label = format!("{} {done}/{total}", i18n.__("子任务进度"));
        content_col = content_col.push(card_field_value(Icon::CheckSquare, label));
    }
    content_col = content_col.extend(additional_fields);
    let show_labels = show(KanbanCardField::Labels);
    let labels = app
        .task_labels
        .iter()
        .filter(|label| show_labels && task.label_ids.contains(&label.id));
    content_col = content_col.push(
        row(crate::work_views::TaskFlag::ALL.map(|flag| task_flag_badge(i18n, flag, task)))
            .extend(labels.map(task_label_badge))
            .spacing(4)
            .wrap(),
    );
    for field in TaskVersionField::ALL {
        let ids = task.version_ids(field);
        if !ids.is_empty() {
            let releases = app.task_releases.iter().map(|release| &release.definition)
                .filter(|release| ids.contains(&release.id));
            content_col = content_col.push(row(releases.map(task_label_badge)).spacing(4).wrap());
        }
    }
    if !task.module_ids.is_empty() {
        let modules = app.task_modules.iter().map(|module| &module.definition)
            .filter(|module| task.module_ids.contains(&module.id));
        content_col = content_col.push(row(modules.map(task_label_badge)).spacing(4).wrap());
    }

    if task.retry_count > 0 {
        let retry_row = row![
            text(desktop_i18n::I18n::new(app.desktop_locale).__("重试次数")).size(10),
            text(task.retry_count.to_string()).size(10).style(|theme: &Theme| {
                iced::widget::text::Style {
                    color: Some(theme.extended_palette().background.base.text),
                }
            }),
        ]
        .spacing(4)
        .align_y(Alignment::Center);
        content_col = content_col.push(retry_row);
    }

    if let Some(duration_ms) = task.display_execution_duration_ms(now_ms) {
        let duration_text = if task.status == TaskStatus::Running {
            desktop_i18n::I18n::new(app.desktop_locale)
                .format("执行中 %s", &[(format_duration_ms(duration_ms)).into()])
                .expect("valid task display template")
        } else {
            desktop_i18n::I18n::new(app.desktop_locale)
                .format("已执行 %s", &[(format_duration_ms(duration_ms)).into()])
                .expect("valid task display template")
        };
        let duration_row = row![
            text("⏱").size(10),
            text(duration_text).size(10).style(|theme: &Theme| iced::widget::text::Style {
                color: Some(theme.extended_palette().background.base.text),
            }),
        ]
        .spacing(4)
        .align_y(Alignment::Center);
        content_col = content_col.push(duration_row);
    }

    if task.status == TaskStatus::Failed {
        let failed_reason = task
            .last_error
            .as_deref()
            .unwrap_or(desktop_i18n::I18n::new(app.desktop_locale).__("未知错误"));
        let reason_text = text(
            desktop_i18n::I18n::new(app.desktop_locale)
                .format("失败原因: %s", &[(failed_reason).into()])
                .expect("valid task display template"),
        )
        .size(10)
        .wrapping(iced::widget::text::Wrapping::Word)
        .style(|theme: &Theme| iced::widget::text::Style { color: Some(theme.palette().danger) });
        content_col = content_col.push(container(reason_text).width(Length::Fill));
    }
    if task.status == TaskStatus::Paused {
        let paused_reason = task
            .pause_reason
            .as_deref()
            .unwrap_or(desktop_i18n::I18n::new(app.desktop_locale).__("人工暂停"));
        let reason_text = text(
            desktop_i18n::I18n::new(app.desktop_locale)
                .format("暂停原因: %s", &[(paused_reason).into()])
                .expect("valid task display template"),
        )
        .size(10)
        .wrapping(iced::widget::text::Wrapping::Word)
        .style(|theme: &Theme| iced::widget::text::Style {
            color: Some(theme.extended_palette().warning.base.color),
        });
        content_col = content_col.push(container(reason_text).width(Length::Fill));
    }


    let card =
        container(content_col).width(Length::Fill).padding([12, 12]).style(move |theme: &Theme| {
            let bg = if is_dragging {
                theme.palette().primary.scale_alpha(0.14)
            } else if is_selected && shared_bulk_pending.is_some() {
                theme.palette().primary.scale_alpha(0.11)
            } else if is_selected {
                theme.palette().text.scale_alpha(0.115)
            } else if theme.palette().background.r
                + theme.palette().background.g
                + theme.palette().background.b
                < 1.5
            {
                theme.extended_palette().background.weak.color.scale_alpha(0.18)
            } else {
                theme.palette().background
            };
            let border_color = if is_dragging {
                theme.palette().primary.scale_alpha(0.92)
            } else if is_selected {
                theme.palette().text.scale_alpha(0.26)
            } else {
                theme.extended_palette().background.strong.color.scale_alpha(0.56)
            };
            container::Style {
                background: Some(Background::Color(bg)),
                border: Border {
                    width: if is_dragging { 2.0 } else { 1.0 },
                    color: border_color,
                    radius: 8.0.into(),
                },
                shadow: iced::Shadow {
                    color: Color::BLACK.scale_alpha(if is_dragging { 0.14 } else { 0.06 }),
                    offset: iced::Vector::new(0.0, 2.0),
                    blur_radius: 5.0,
                },
                ..Default::default()
            }
        });

    if task.archived || app.foreign_project_path.is_some() {
        return button(card)
            .padding(0)
            .style(button::text)
            .on_press(M::from(app.task_open_message(task)))
            .into();
    }
    if display.kanban_grouping != KanbanGrouping::Status {
        let open = button(card)
            .padding(0)
            .style(button::text)
            .on_press(M::from(app.task_open_message(task)));
        return with_task_menu(app, task, open.into(), context_menu.as_ref());
    }
    let mut mouse_area = iced::widget::mouse_area(card).on_press(M::from(
        TaskBoardMessage::DragPending {
            task_id: task.id.clone(),
            from_status: status,
            press_position: cursor_position,
        },
    ));
    if !is_dragging_active {
        mouse_area = mouse_area.on_release(M::from(TaskBoardMessage::CardReleased {
            task_id: task.id.clone(),
        }));
    }

    with_task_menu(app, task, mouse_area.into(), context_menu.as_ref())
}

fn card_field_value<'a, M: 'a>(icon: Icon, label: String) -> Element<'a, M> {
    row![
        icon_svg(icon, 12.0).style(|theme: &Theme, _| svg::Style {
            color: settings_muted_text_style(theme).color,
        }),
        text(label)
            .size(11)
            .wrapping(text::Wrapping::WordOrGlyph)
            .style(settings_muted_text_style),
    ]
    .spacing(5)
    .align_y(Alignment::Center)
    .into()
}

fn subtask_progress<M>(app: &BoardView<'_, M>, parent_id: &str) -> Option<(usize, usize)> {
    if !app.task_parent_ids.values().any(|parent| parent == parent_id) {
        return None;
    }
    let mut children = app
        .task_board_tasks
        .iter()
        .filter(|task| {
            !task.deleted
                && !task.archived
                && app.task_parent_ids.get(&task.id).is_some_and(|parent| parent == parent_id)
        })
        .peekable();
    children.peek()?;
    let workflow = app.task_board_settings.workflow();
    Some(children.fold((0, 0), |(done, total), child| {
        let completed = child.status == TaskStatus::Completed
            || workflow.as_ref().and_then(|flow| flow.status_role(child.status))
                == Some(StatusRole::Done);
        (done + usize::from(completed), total + 1)
    }))
}

fn task_selection_checkbox_style(theme: &Theme, status: checkbox::Status) -> checkbox::Style {
    let mut style = settings_checkbox_style(theme, status);
    style.border.radius = 4.0.into();
    let fill_alpha = match status {
        checkbox::Status::Active { is_checked: true } => 1.0,
        checkbox::Status::Hovered { is_checked: true } => 0.85,
        _ => return style,
    };
    let palette = theme.palette();
    let fill = palette.text.scale_alpha(fill_alpha);
    style.background = fill.into();
    style.border.color = fill;
    style.icon_color = palette.background;
    style
}

fn with_task_menu<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    app: &BoardView<'a, M>,
    task: &Task,
    content: Element<'a, M>,
    context_menu: Option<&(String, f32, f32)>,
) -> Element<'a, M> {
    if app.foreign_project_path.is_some() {
        return content;
    }
    let task_id_for_menu = task.id.clone();
    let right_click = Element::new(RightClickArea::new(
        content,
        Box::new(move |pos| {
            M::from(TaskBoardMessage::ContextMenuOpened {
                task_id: task_id_for_menu.clone(),
                x: pos.x,
                y: pos.y,
            })
        }),
    ));

    if let Some((open_id, x, y)) = context_menu
        && open_id == &task.id
    {
        return PointBelowOverlay::new(
            right_click,
            (app.slots.context_menu)(task.clone()),
        )
        .show(true)
        .anchor(iced::Point::new(*x, *y))
        .gap(2.0)
        .on_close(M::from(TaskBoardMessage::ContextMenuClosed))
        .into();
    }

    right_click
}

#[cfg(test)]
#[path = "board_tests.rs"]
mod board_tests;

use super::{
    BoardView, build_task_card, card_field_value, columns_with_archived, kanban_board,
    kanban_columns, now_ms, schedule_marker, sort_task_cards, subtask_progress, task_flag_badge,
    task_label_badge, task_priority_badge, task_status_marker, task_title, task_title_color,
    with_task_menu,
};
use crate::bulk::ListBulkPicker;
use crate::message::TaskBoardMessage;
use crate::task_type;
use crate::work_views::{
    KanbanCardField, KanbanGrouping, TaskBoardViewMode, TaskFlag, WorkDisplay,
    WorkDisplayGroup, WorkSort,
};
use chrono::NaiveDate;
use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_task_model::{Task, TaskStatus, TaskWorkflow};
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::{
    icon_svg, icons::icon_btn_svg_style, settings_muted_text_style, settings_segment_button_style,
};
use iced::widget::{button, column, container, mouse_area, responsive, row, scrollable, text};
use iced::{Alignment, Border, Element, Font, Length, Theme};
use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, HashMap, HashSet};
use vw_api_agent_scheduler::{
    AgentSchedulerTaskPropertyDto as Property, AgentSchedulerTaskPropertyKind as PropertyKind,
    AgentSchedulerTaskPropertyValue as PropertyValue,
};

mod gantt;
pub(super) mod list_bulk;
mod swimlanes;
mod table;

pub use gantt::{gantt_body_scroll_id, gantt_header_scroll_id};

const COLUMN_WIDTH: f32 = 240.0;
const COLUMN_GAP: f32 = 12.0;

pub struct DisplayView<'a> {
    pub mode: TaskBoardViewMode,
    pub options: WorkDisplay,
    pub collapsed: &'a HashSet<WorkDisplayGroup>,
    pub agent_labels: HashMap<&'a str, &'a str>,
    pub project_label: Option<String>,
    pub show_project_heading: bool,
    pub task_properties: &'a [Property],
    pub viewed_at_ms: &'a BTreeMap<String, u64>,
    pub status_filtered: bool,
    pub allow_legacy_reorder: bool,
    pub list_bulk_pending: bool,
    pub table_hovered_row: Option<&'a str>,
    pub table_renaming_row: Option<&'a str>,
}

pub fn build_work_display<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    app: &BoardView<'a, M>,
    display: DisplayView<'a>,
    detailed: impl FnOnce(Vec<&'a Task>) -> Element<'a, M>,
) -> Element<'a, M> {
    let gantt_workflow = (display.mode == TaskBoardViewMode::Gantt).then(|| {
        app.task_board_settings
            .workflow()
            .unwrap_or_else(|| desktop_task_model::default_task_workflow().into())
    });
    let (tasks, status_order) = ordered_tasks(
        app,
        &display.options,
        display.task_properties,
        display.viewed_at_ms,
        gantt_workflow.as_ref(),
    );

    match display.mode {
        TaskBoardViewMode::Detailed => detailed(tasks),
        TaskBoardViewMode::Kanban if display.options.kanban_grouping == KanbanGrouping::Assignee => {
            assignee_board(app, &display, &tasks)
        }
        TaskBoardViewMode::Kanban => kanban_board(
            app,
            Some(&tasks),
            display.options.hide_empty_statuses,
            display.allow_legacy_reorder,
            &display.options,
            Some(display.list_bulk_pending),
        ),
        TaskBoardViewMode::List => rows_view(app, &display, &tasks),
        TaskBoardViewMode::Table => table::view(app, &display, &tasks),
        TaskBoardViewMode::Swimlane => swimlanes::view(app, &display, &tasks, &status_order),
        TaskBoardViewMode::Gantt => gantt::view(app, &display, &tasks, gantt_workflow.as_ref()),
    }
}

pub fn detailed_tasks<'a, M: Clone + From<TaskBoardMessage>>(
    app: &BoardView<'a, M>,
    options: &WorkDisplay,
    task_properties: &[Property],
    viewed_at_ms: &BTreeMap<String, u64>,
) -> Vec<&'a Task> {
    ordered_tasks(app, options, task_properties, viewed_at_ms, None).0
}

fn ordered_tasks<'a, M: Clone + From<TaskBoardMessage>>(
    app: &BoardView<'a, M>,
    options: &WorkDisplay,
    task_properties: &[Property],
    viewed_at_ms: &BTreeMap<String, u64>,
    gantt_workflow: Option<&TaskWorkflow>,
) -> (Vec<&'a Task>, HashMap<TaskStatus, usize>) {
    let mut tasks = app
        .task_board_tasks
        .iter()
        .filter(|task| {
            !task.deleted
                && (options.show_subtasks || !app.task_parent_ids.contains_key(&task.id))
                && gantt_workflow.is_none_or(|workflow| {
                    crate::work_gantt::task_visible(task, workflow, options.gantt_show_completed)
                })
                && app.task_visible.as_ref().is_none_or(|visible| visible(task))
        })
        .collect::<Vec<_>>();
    let status_order = match gantt_workflow {
        Some(workflow) => workflow.statuses().iter().enumerate()
            .map(|(rank, definition)| (definition.status, rank))
            .collect::<HashMap<_, _>>(),
        None => kanban_columns(app, &tasks).iter().enumerate()
            .map(|(rank, column)| (column.status, rank))
            .collect(),
    };
    if gantt_workflow.is_none() {
        tasks.retain(|task| {
            status_order.contains_key(&task.status) || (task.archived && app.task_visible.is_some())
        });
    }
    if gantt_workflow.is_some() && options.sort == WorkSort::Manual {
        let options = WorkDisplay { sort: WorkSort::StartDate, ..options.clone() };
        sort_tasks(&mut tasks, &options, &status_order, task_properties, viewed_at_ms);
    } else {
        sort_tasks(&mut tasks, options, &status_order, task_properties, viewed_at_ms);
    }
    (tasks, status_order)
}

fn sort_tasks(
    tasks: &mut [&Task],
    options: &WorkDisplay,
    status_order: &HashMap<TaskStatus, usize>,
    properties: &[Property],
    viewed_at_ms: &BTreeMap<String, u64>,
) {
    sort_task_cards(tasks);
    match &options.sort {
        WorkSort::Manual => {
            tasks.sort_by(|left, right| {
                left.order
                    .cmp(&right.order)
                    .then_with(|| left.created_at_ms.cmp(&right.created_at_ms))
                    .then_with(|| left.id.cmp(&right.id))
            });
            return;
        }
        WorkSort::Status => {
            tasks.sort_by_cached_key(|task| {
                status_order.get(&task.status).map_or(usize::MAX, |rank| {
                    if options.ascending { *rank } else { status_order.len() - *rank }
                })
            });
            return;
        }
        WorkSort::TaskType => {
            tasks.sort_by(|left, right| {
                let order = left.task_type.cmp(&right.task_type);
                if options.ascending { order } else { order.reverse() }
            });
            return;
        }
        WorkSort::DueDate => {
            sort_optional(tasks, options.ascending, |task| {
                task.due_date.as_deref().and_then(parse_date)
            });
            return;
        }
        WorkSort::StartDate => {
            sort_optional(tasks, options.ascending, |task| {
                task.start_date.as_deref().and_then(parse_date)
            });
            return;
        }
        WorkSort::Property(id) => {
            let property = properties.iter().find(|property| !property.archived && property.id == *id);
            match property.map(|property| property.kind) {
                Some(PropertyKind::Number) => {
                    sort_optional(tasks, options.ascending, |task| match task.properties.get(id) {
                        Some(PropertyValue::Number(raw)) => SortNumber::parse(raw),
                        _ => None,
                    });
                    return;
                }
                Some(PropertyKind::Date) => {
                    sort_optional(tasks, options.ascending, |task| match task.properties.get(id) {
                        Some(PropertyValue::Date(raw)) => parse_date(raw),
                        _ => None,
                    });
                    return;
                }
                _ => {}
            }
        }
        WorkSort::Created => {}
        WorkSort::Updated => tasks.sort_by_key(|task| Reverse(updated_at(task))),
        WorkSort::Viewed | WorkSort::Resolved => {
            sort_optional(tasks, options.ascending, |task| {
                options.sort.event_timestamp(task, viewed_at_ms.get(&task.id).copied())
            });
            return;
        }
        WorkSort::Priority => tasks.sort_by_key(|task| Reverse(task.priority)),
        WorkSort::Title => {
            tasks.sort_by_cached_key(|task| Reverse(task_title(task).to_lowercase()))
        }
    }
    if options.ascending {
        tasks.reverse();
    }
}

fn sort_optional<K: Ord>(
    tasks: &mut [&Task],
    ascending: bool,
    key: impl Fn(&Task) -> Option<K>,
) {
    if ascending {
        tasks.sort_by_cached_key(|task| {
            let key = key(task);
            (key.is_none(), key)
        });
    } else {
        tasks.sort_by_cached_key(|task| {
            let key = key(task);
            (key.is_none(), key.map(Reverse))
        });
    }
}

fn parse_date(raw: &str) -> Option<NaiveDate> {
    raw.trim().parse().ok()
}

enum SortNumber {
    Integer(i128),
    Fractional(f64),
}

impl SortNumber {
    fn parse(raw: &str) -> Option<Self> {
        let number: serde_json::Number = raw.trim().parse().ok()?;
        if let Some(value) = number.as_i64().map(i128::from).or_else(|| number.as_u64().map(i128::from)) {
            return Some(Self::Integer(value));
        }
        number.as_f64().filter(|value| value.is_finite()).map(Self::Fractional)
    }
}

impl Ord for SortNumber {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Integer(left), Self::Integer(right)) => left.cmp(right),
            (Self::Integer(left), Self::Fractional(right)) => left
                .cmp(&(*right as i128))
                .then_with(|| 0.0_f64.partial_cmp(&right.fract()).unwrap_or(Ordering::Equal)),
            (Self::Fractional(_), Self::Integer(_)) => other.cmp(self).reverse(),
            (Self::Fractional(left), Self::Fractional(right)) => {
                left.partial_cmp(right).unwrap_or(Ordering::Equal)
            }
        }
    }
}

impl PartialOrd for SortNumber {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for SortNumber {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for SortNumber {}

fn updated_at(task: &Task) -> u64 {
    if task.updated_at_ms == 0 { task.created_at_ms } else { task.updated_at_ms }
}

pub(super) fn scrollbar() -> scrollable::Scrollbar {
    scrollable::Scrollbar::new().width(4).scroller_width(4)
}

pub(super) fn well_style(theme: &Theme, drop_target: bool) -> container::Style {
    container::Style {
        background: Some(theme.palette().text.scale_alpha(0.035).into()),
        border: Border {
            color: if drop_target {
                theme.palette().primary.scale_alpha(0.75)
            } else {
                theme.palette().text.scale_alpha(0.10)
            },
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub(super) fn empty<'a, M: 'a>(locale: config_ui::DesktopLocale) -> Element<'a, M> {
    container(text(I18n::new(locale).__("无任务")).size(13).style(settings_muted_text_style))
        .center_x(Length::Fill)
        .padding(22)
        .into()
}

fn strong() -> Font {
    Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT }
}

fn status_field<'a, M: 'a>(status: TaskStatus, label: String, heading: bool) -> Element<'a, M> {
    row![
        task_status_marker(status),
        text(label)
            .size(13)
            .font(if heading { strong() } else { Font::DEFAULT })
            .wrapping(text::Wrapping::None),
    ]
    .spacing(7)
    .align_y(Alignment::Center)
    .into()
}

pub(super) fn status_heading<'a, M: 'a>(
    status: TaskStatus,
    label: String,
    count: usize,
) -> Element<'a, M> {
    row![
        status_field(status, label, true),
        text(count.to_string()).size(12).style(settings_muted_text_style),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

fn group_button<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    content: Element<'a, M>,
    group: WorkDisplayGroup,
    collapsed: bool,
) -> Element<'a, M> {
    button(
        row![text(if collapsed { "▸" } else { "▾" }).size(13), content]
            .spacing(8)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([8, 10])
    .style(|theme, status| settings_segment_button_style(theme, status, false))
    .on_press(M::from(TaskBoardMessage::ToggleWorkDisplayGroup(group)))
    .into()
}



fn rows_view<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    app: &BoardView<'a, M>,
    display: &DisplayView<'a>,
    tasks: &[&'a Task],
) -> Element<'a, M> {
    let i18n = I18n::new(app.desktop_locale);
    let mut body = column![].width(Length::Fill).spacing(4);
    let mut has_group = false;
    let mut selected_tasks = Vec::new();
    for column in columns_with_archived(app, tasks) {
        if display.options.hidden_statuses.contains(&column.status) {
            continue;
        }
        let members = tasks
            .iter()
            .copied()
            .filter(|task| task.status == column.status)
            .collect::<Vec<_>>();
        if display.options.hide_empty_statuses && members.is_empty() {
            continue;
        }
        has_group = true;
        let label = if matches!(column.status, TaskStatus::Custom(_)) {
            column.label
        } else {
            i18n.__(&column.label).to_owned()
        };
        let group = WorkDisplayGroup::Status(column.status);
        let collapsed = display.collapsed.contains(&group);
        let mut group_ids = Vec::new();
        let mut group_selected = 0;
        for task in members.iter().copied().filter(|task| app.task_selectable(task)) {
            group_ids.push(task.id.clone());
            if app.task_board_selected_tasks.contains(&task.id) {
                group_selected += 1;
                selected_tasks.push(task);
            }
        }
        let group_selection = list_bulk::selection_control(
            i18n,
            group_ids,
            group_selected,
            display.list_bulk_pending,
            true,
        );
        let toggle = button(
            row![
                text(if collapsed { "▸" } else { "▾" }).size(13),
                status_heading(column.status, label, members.len())
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([8, 9])
        .style(|theme, status| {
            let mut style = settings_segment_button_style(theme, status, false);
            style.border.width = 0.0;
            if status == button::Status::Active {
                style.background = None;
            }
            style
        })
        .on_press(M::from(TaskBoardMessage::ToggleWorkDisplayGroup(group)));
        body = body.push(
            container(row![group_selection, toggle].align_y(Alignment::Center))
                .width(Length::Fill)
                .style(|theme: &Theme| {
                    let style = settings_segment_button_style(theme, button::Status::Active, false);
                    container::Style {
                        background: style.background,
                        border: style.border,
                        ..Default::default()
                    }
                }),
        );
        if !collapsed {
            if members.is_empty() {
                body = body.push(empty(app.desktop_locale));
            } else {
                body = body.extend(members.into_iter().map(|task| {
                    selectable_list_row(app, display, task, i18n)
                }));
            }
        }
        body = body.push(iced::widget::Space::new().height(8));
    }
    if !has_group {
        body = body.push(empty(app.desktop_locale));
    }
    let list = scrollable(container(body).width(Length::Fill).padding([0, 7]))
        .direction(scrollable::Direction::Vertical(scrollbar()))
        .width(Length::Fill)
        .height(Length::Fill);
    list_bulk::with_toolbar(app, list, &selected_tasks, display.list_bulk_pending)
}

fn selectable_list_row<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    app: &BoardView<'a, M>,
    display: &DisplayView<'a>,
    task: &'a Task,
    i18n: I18n,
) -> Element<'a, M> {
    let selectable = app.task_selectable(task);
    let selected = selectable && app.task_board_selected_tasks.contains(&task.id);
    let selection = list_bulk::selection_control(
        i18n,
        selectable.then(|| task.id.clone()).into_iter().collect(),
        usize::from(selected),
        display.list_bulk_pending,
        false,
    );
    let detail = list_row(app, display, task, i18n);
    let detail = task_row_with_menu(app, task, detail);
    let row = container(row![selection, detail].align_y(Alignment::Center).width(Length::Fill))
        .width(Length::Fill)
        .style(move |theme: &Theme| container::Style {
            background: selected.then(|| theme.palette().primary.scale_alpha(0.11).into()),
            border: iced::border::rounded(6),
            ..Default::default()
        });
    if selectable && list_bulk::cell_editor(app).is_some() {
        track_row_hover(task, row.into())
    } else {
        row.into()
    }
}

fn track_row_hover<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    task: &Task,
    row: Element<'a, M>,
) -> Element<'a, M> {
    mouse_area(row)
        .on_enter(M::from(TaskBoardMessage::HoverTaskTableRow {
            task_id: task.id.clone(),
            hovered: true,
        }))
        .on_exit(M::from(TaskBoardMessage::HoverTaskTableRow {
            task_id: task.id.clone(),
            hovered: false,
        }))
        .into()
}

fn task_row_button<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    open: TaskBoardMessage,
    content: Element<'a, M>,
) -> Element<'a, M> {
    button(content)
        .padding(0)
        .width(Length::Fill)
        .style(|theme, status| {
            let mut style = button::text(theme, status);
            style.border = style.border.rounded(6);
            style.background = match status {
                button::Status::Hovered => Some(theme.palette().primary.scale_alpha(0.06).into()),
                button::Status::Pressed => Some(theme.palette().primary.scale_alpha(0.12).into()),
                _ => None,
            };
            style
        })
        .on_press(M::from(open))
        .into()
}

fn task_row_with_menu<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    app: &BoardView<'a, M>,
    task: &Task,
    row: Element<'a, M>,
) -> Element<'a, M> {
    if task.archived {
        row
    } else {
        with_task_menu(app, task, row, app.task_board_context_menu.as_ref())
    }
}

fn task_row_id<'a, M: 'a>(task: &'a Task, width: u32) -> Element<'a, M> {
    container(
        text(&task.id).size(11).wrapping(text::Wrapping::None).style(settings_muted_text_style),
    )
    .width(width)
    .clip(true)
    .into()
}

fn task_row_title<'a, M: 'a>(task: &Task, i18n: I18n) -> Element<'a, M> {
    let title = text(task_title(task))
        .size(14)
        .wrapping(text::Wrapping::None)
        .color_maybe(task_title_color(task));
    row![container(title).width(Length::Fill).clip(true)]
    .extend(schedule_marker(task, i18n))
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

fn list_row<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    app: &BoardView<'a, M>,
    display: &DisplayView<'a>,
    task: &'a Task,
    i18n: I18n,
) -> Element<'a, M> {
    let fields = &display.options.card_fields;
    let editor = list_bulk::cell_editor(app).cloned();
    let show_rename = (!display.list_bulk_pending
        && display.table_hovered_row == Some(task.id.as_str()))
        || display.table_renaming_row == Some(task.id.as_str());
    let open = app.task_open_message(task);
    let status = super::task_status_label(app, task.status);
    let priority = fields.contains(&KanbanCardField::Priority).then_some(task.priority);
    let assignee = fields
        .contains(&KanbanCardField::Assignee)
        .then(|| assignee_label(task.assignee.trim(), i18n));
    let start = fields.contains(&KanbanCardField::StartDate).then(|| {
        task.start_date
            .as_deref()
            .map(str::trim)
            .filter(|date| !date.is_empty())
            .unwrap_or_else(|| i18n.__("开始日期"))
    });
    let due = fields.contains(&KanbanCardField::DueDate).then(|| {
        task.due_date
            .as_deref()
            .map(str::trim)
            .filter(|date| !date.is_empty())
            .unwrap_or_else(|| i18n.__("截止日期"))
    });
    let labels: Option<Vec<_>> = fields.contains(&KanbanCardField::Labels).then(|| {
        app.task_labels.iter().filter(|label| task.label_ids.contains(&label.id)).collect()
    });
    let progress = fields
        .contains(&KanbanCardField::SubtaskProgress)
        .then(|| subtask_progress(app, &task.id))
        .flatten();
    let properties = display.task_properties.iter().filter(|field| {
        !field.archived && display.options.card_property_ids.contains(&field.id)
    }).collect::<Vec<_>>();
    responsive(move |size| {
        let field = |picker: ListBulkPicker, value: Element<'a, M>| match &editor {
            Some(editor) if picker.can_edit_cell(task) => {
                editor(task, picker, value, Length::Shrink)
            }
            _ => value,
        };
        let compact = size.width < 560.0;
        let kind = if compact {
            task_type::marker(i18n, task.task_type)
        } else {
            task_type::badge(i18n, task.task_type)
        };
        let rename = editor
            .as_ref()
            .filter(|_| ListBulkPicker::Title.can_edit_cell(task))
            .map(|editor| {
                let trigger = show_rename.then(|| {
                    editor(
                        task,
                        ListBulkPicker::Title,
                        icon_svg(Icon::Pencil, 14.0).style(icon_btn_svg_style).into(),
                        Length::Shrink,
                    )
                });
                container(row![].extend(trigger)).center_x(24).center_y(28).into()
            });
        let headline = row![
            task_row_id(task, if compact { 66 } else { 82 }),
            field(ListBulkPicker::TaskType, kind),
            task_row_button(open.clone(), task_row_title(task, i18n)),
        ]
        .extend(rename)
        .spacing(7)
        .align_y(Alignment::Center)
        .width(Length::Fill);
        let status =
            field(ListBulkPicker::Status, status_field(task.status, status.clone(), false));
        let mut metadata = row![status].spacing(7).align_y(Alignment::Center);
        if let Some(priority) = priority {
            metadata =
                metadata.push(field(ListBulkPicker::Priority, task_priority_badge(i18n, priority)));
        }
        if let Some(name) = assignee {
            let value =
                container(SingleLineLabel::new(name.to_owned(), 12.0).shrink()).max_width(94);
            metadata = metadata.push(field(ListBulkPicker::Assignee, value.into()));
        }
        if let Some(start) = start {
            metadata = metadata.push(field(
                ListBulkPicker::StartCalendar,
                card_field_value(Icon::Calendar, start.to_owned()),
            ));
        }
        if let Some(due) = due {
            metadata = metadata.push(field(
                ListBulkPicker::DueDate,
                card_field_value(Icon::Calendar, due.to_owned()),
            ));
        }
        if let Some((done, total)) = progress {
            let value = format!("{} {done}/{total}", i18n.__("子任务进度"));
            metadata = metadata.push(card_field_value(Icon::CheckSquare, value));
        }
        if let Some(labels) = &labels {
            let value = if labels.is_empty() {
                text(i18n.__("标签")).size(12).style(settings_muted_text_style).into()
            } else {
                container(row(labels.iter().copied().map(task_label_badge)).spacing(4))
                    .max_width(156)
                    .clip(true)
                    .into()
            };
            metadata = metadata.push(field(ListBulkPicker::Labels, value));
        }
        for flag in TaskFlag::ALL {
            metadata =
                metadata.push(field(ListBulkPicker::Flag(flag), task_flag_badge(i18n, flag, task)));
        }
        for property in &properties {
            let value = task.properties.get(&property.id).map_or_else(
                || i18n.__("未设置").to_owned(),
                |value| super::task_property_value_label(i18n, Some(property), value),
            );
            let label = format!("{} · {value}", property.name);
            let label = container(card_field_value(Icon::Sliders, label)).max_width(168).clip(true);
            metadata = metadata.push(field(ListBulkPicker::Property(property.id.clone()), label.into()));
        }
        let metadata = metadata.wrap().vertical_spacing(3);
        if compact {
            column![headline, metadata].spacing(3).padding([6, 9]).into()
        } else {
            row![
                container(headline).width(Length::FillPortion(3)),
                container(metadata.align_x(Alignment::End)).align_right(Length::FillPortion(2)),
            ]
            .align_y(Alignment::Center)
            .spacing(10)
            .padding([8, 11])
            .into()
        }
    })
    .height(Length::Shrink)
    .into()
}

fn assignee_label<'a>(name: &'a str, i18n: I18n) -> &'a str {
    if name.is_empty() { i18n.__("未分配") } else { name }
}

fn assignee_board<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    app: &BoardView<'a, M>,
    display: &DisplayView<'a>,
    tasks: &[&'a Task],
) -> Element<'a, M> {
    let pending = display.list_bulk_pending;
    if tasks.is_empty() {
        return list_bulk::with_toolbar(app, empty(app.desktop_locale), &[], pending);
    }
    let i18n = I18n::new(app.desktop_locale);
    let now = now_ms();
    let mut groups = BTreeMap::<&str, Vec<&Task>>::new();
    for &task in tasks {
        groups.entry(task.assignee.trim()).or_default().push(task);
    }
    let mut selected_tasks = Vec::new();
    let columns = row(groups.into_iter().map(|(assignee, tasks)| {
        let header = row![
            list_bulk::group_checkbox(app, &tasks, &mut selected_tasks, pending),
            SingleLineLabel::new(assignee_label(assignee, i18n).to_owned(), 13.0).font(strong()),
            text(tasks.len().to_string()).size(12).style(settings_muted_text_style),
        ]
        .align_y(Alignment::Center)
        .spacing(8);
        let cards = column(tasks.into_iter().map(|task| {
            build_task_card(
                app,
                task,
                task.status,
                false,
                false,
                app.cursor_position,
                (*app.task_board_context_menu).clone(),
                now,
                &display.options,
                Some(pending),
            )
        }))
        .width(Length::Fill)
        .spacing(7);
        let cards = scrollable(container(cards).padding([0, 7]))
            .direction(scrollable::Direction::Vertical(scrollbar()))
            .width(Length::Fill)
            .height(Length::Fill);
        container(column![container(header).padding([0, 7]), cards].spacing(10))
            .width(COLUMN_WIDTH)
            .height(Length::Fill)
            .padding([12, 5])
            .style(|theme| well_style(theme, false))
            .into()
    }))
    .spacing(COLUMN_GAP)
    .height(Length::Fill);
    let board = scrollable(columns)
        .direction(scrollable::Direction::Horizontal(scrollbar()))
        .width(Length::Fill)
        .height(Length::Fill);
    list_bulk::with_toolbar(app, board, &selected_tasks, pending)
}

#[cfg(test)]
#[path = "display_tests.rs"]
mod tests;

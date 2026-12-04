use super::{
    BoardView, DisplayView, columns_with_archived, empty, group_button, list_bulk, scrollbar,
    status_field, status_heading, strong, task_flag_badge, task_label_badge, task_priority_badge,
    task_row_button, task_row_title, task_row_with_menu, updated_at,
};
use super::super::task_property_value_label;
use crate::bulk::ListBulkPicker;
use crate::message::TaskBoardMessage;
use crate::task_type;
use crate::work_views::{TableColumn, TableGrouping, TaskFlag, WorkDisplayGroup};
use desktop_assets::assets::Icon;
use desktop_i18n::{I18n, chat_time::format_chat_time_label};
use desktop_task_model::{Task, TaskStatus};
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::{
    icon_svg,
    icons::{icon_btn_style, icon_btn_tooltip_style},
    settings_muted_text_style,
    theme::is_dark_theme,
};
use iced::widget::{
    Space, button, column, container, mouse_area, row, scrollable, svg, text, tooltip,
};
use iced::{Alignment, Border, Color, Element, Length, Theme};
use std::collections::{BTreeMap, HashMap, HashSet};
use vw_api_agent_scheduler::{
    AgentSchedulerTaskPropertyDto as Property, AgentSchedulerTaskPropertyKind as PropertyKind,
    AgentSchedulerTaskPropertyValue as PropertyValue,
};

const SELECTION_WIDTH: u32 = 40;
const TITLE_WIDTH: u32 = 290;
const ROW_HEIGHT: u32 = 36;
const TITLE_ACTION_WIDTH: u32 = 26;
const PROPERTY_WIDTH: u32 = 160;

#[derive(Clone, Copy)]
pub(super) struct Entry<'a> {
    pub(super) task: &'a Task,
    pub(super) root: &'a Task,
    pub(super) depth: usize,
}

struct Group<'a> {
    key: String,
    label: String,
    status: Option<TaskStatus>,
    rank: usize,
    rows: Vec<Entry<'a>>,
}

pub(super) fn view<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    app: &BoardView<'a, M>,
    display: &DisplayView<'a>,
    tasks: &[&'a Task],
) -> Element<'a, M> {
    let i18n = I18n::new(app.desktop_locale);
    let options = &display.options;
    let columns = TableColumn::ALL
        .into_iter()
        .filter(|column| options.shows_table_column(*column))
        .collect::<Vec<_>>();
    let properties = options.table_property_ids.iter().filter_map(|id| {
        display.task_properties.iter().find(|field| !field.archived && &field.id == id)
    }).collect::<Vec<_>>();
    let width = SELECTION_WIDTH + TITLE_WIDTH
        + columns.iter().copied().map(column_width).sum::<u32>()
        + PROPERTY_WIDTH * properties.len() as u32;
    let entries =
        table_entries(tasks, app.task_parent_ids, options.table_hierarchy && options.show_subtasks);
    let selected_tasks: Vec<_> = entries
        .iter()
        .map(|entry| entry.task)
        .filter(|task| {
            app.task_selectable(task) && app.task_board_selected_tasks.contains(&task.id)
        })
        .collect();
    let groups = groups(app, display, tasks, entries, i18n);
    let empty_table = match &groups {
        TableRows::Flat(entries) => entries.is_empty(),
        TableRows::Grouped(groups) => groups.is_empty(),
    };
    let mut task_ids = Vec::new();
    let mut selected_count = 0;
    let mut render_row = |entry: Entry<'a>| {
        if app.task_selectable(entry.task) {
            task_ids.push(entry.task.id.clone());
            selected_count += usize::from(app.task_board_selected_tasks.contains(&entry.task.id));
        }
        task_row(app, display, &columns, &properties, entry, i18n)
    };
    let mut rows = column![].width(width);
    match groups {
        TableRows::Flat(entries) => rows = rows.extend(entries.into_iter().map(&mut render_row)),
        TableRows::Grouped(groups) => {
            for group in groups {
                let target = WorkDisplayGroup::Table(options.table_grouping.clone(), group.key);
                let collapsed = display.collapsed.contains(&target);
                let count = group.rows.len();
                let heading = if let Some(status) = group.status {
                    status_heading(status, group.label, count)
                } else {
                    row![
                        SingleLineLabel::new(group.label, 13.0).font(strong()).shrink(),
                        text(count.to_string()).size(12).style(settings_muted_text_style),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .into()
                };
                rows = rows.push(group_button(heading, target, collapsed));
                if !collapsed {
                    rows = rows.extend(group.rows.into_iter().map(&mut render_row));
                }
            }
        }
    }
    if empty_table {
        rows = rows.push(empty(app.desktop_locale));
    }

    let heading = |label: &'static str| {
        text(i18n.__(label)).size(12).font(strong()).wrapping(text::Wrapping::None)
    };
    let selection = list_bulk::selection_control(
        i18n,
        task_ids,
        selected_count,
        display.list_bulk_pending,
        true,
    );
    let header =
        row![cell(selection, SELECTION_WIDTH, true), cell(heading("任务"), TITLE_WIDTH, true),]
            .extend(
                columns
                    .iter()
                    .copied()
                    .map(|column| cell(heading(column.label()), column_width(column), true)),
            )
            .extend(properties.iter().map(|field| {
                cell(
                    SingleLineLabel::new(field.name.clone(), 12.0).font(strong()).shrink(),
                    PROPERTY_WIDTH,
                    true,
                )
            }));
    let body = scrollable(container(rows).padding([0, 7]))
        .direction(scrollable::Direction::Vertical(scrollbar()))
        .width(Length::Fill)
        .height(Length::Fill);
    let table = scrollable(
        column![container(header).padding([0, 7]), body].width(width + 14).height(Length::Fill),
    )
    .direction(scrollable::Direction::Horizontal(scrollbar()))
    .width(Length::Fill)
    .height(Length::Fill);
    let add_column = app.slots.table_column_picker.as_ref().map(|picker| {
        cell(picker(app.foreign_project_path), 46, true)
    });
    let table = row![table].extend(add_column).height(Length::Fill);
    list_bulk::with_toolbar(app, table, &selected_tasks, display.list_bulk_pending)
}

enum TableRows<'a> {
    Flat(Vec<Entry<'a>>),
    Grouped(Vec<Group<'a>>),
}

fn groups<'a, M>(
    app: &BoardView<'a, M>,
    display: &DisplayView<'a>,
    tasks: &[&'a Task],
    entries: Vec<Entry<'a>>,
    i18n: I18n,
) -> TableRows<'a>
where
    M: Clone + From<TaskBoardMessage>,
{
    let grouping = &display.options.table_grouping;
    let property = match grouping {
        TableGrouping::Property(id) => display.task_properties.iter().find(|property| {
            property.id == *id
                && !property.archived
                && matches!(property.kind, PropertyKind::SingleSelect | PropertyKind::Checkbox)
        }),
        _ => None,
    };
    if matches!(grouping, TableGrouping::None)
        || (matches!(grouping, TableGrouping::Property(_)) && property.is_none())
    {
        return TableRows::Flat(entries);
    }

    let mut groups = BTreeMap::<String, Group<'a>>::new();
    let mut ranks = HashMap::new();
    if *grouping == TableGrouping::Status {
        for (rank, column) in columns_with_archived(app, tasks).into_iter().enumerate() {
            ranks.insert(column.status, rank);
            if !display.options.hide_empty_statuses {
                let key = status_key(column.status);
                groups.insert(
                    key.clone(),
                    Group {
                        key,
                        label: super::super::task_status_label(app, column.status),
                        status: Some(column.status),
                        rank,
                        rows: Vec::new(),
                    },
                );
            }
        }
    }
    for entry in entries {
        let task = entry.root;
        let (key, label, status, rank) = match grouping {
            TableGrouping::None => unreachable!("ungrouped table returns before building groups"),
            TableGrouping::Status => (
                status_key(task.status),
                super::super::task_status_label(app, task.status),
                Some(task.status),
                ranks.get(&task.status).copied().unwrap_or(usize::MAX),
            ),
            TableGrouping::Assignee => {
                let assignee = task.assignee.trim();
                if assignee.is_empty() {
                    ("unset".into(), i18n.__("未分配").into(), None, usize::MAX)
                } else {
                    (
                        format!("assignee:{assignee}"),
                        assignee_label(display, i18n, assignee).into(),
                        None,
                        0,
                    )
                }
            }
            TableGrouping::Project => (
                "project".to_owned(),
                display.project_label.as_deref().unwrap_or_else(|| i18n.__("项目")).into(),
                None,
                0,
            ),
            TableGrouping::Property(_) => property_group(property, task, i18n),
        };
        groups
            .entry(key.clone())
            .or_insert_with(|| Group { key, label, status, rank, rows: Vec::new() })
            .rows
            .push(entry);
    }
    let mut groups = groups.into_values().collect::<Vec<_>>();
    groups.sort_by(|left, right| {
        (left.rank, &left.label, &left.key).cmp(&(right.rank, &right.label, &right.key))
    });
    TableRows::Grouped(groups)
}

fn status_key(status: TaskStatus) -> String {
    format!("{status:?}")
}

fn property_group(
    property: Option<&Property>,
    task: &Task,
    i18n: I18n,
) -> (String, String, Option<TaskStatus>, usize) {
    let Some(property) = property else {
        return ("unset".into(), i18n.__("未设置").into(), None, usize::MAX);
    };
    match (property.kind, task.properties.get(&property.id)) {
        (PropertyKind::SingleSelect, Some(PropertyValue::SingleSelect(id))) => {
            let option = property.options.iter().enumerate().find(|(_, option)| option.id == *id);
            if let Some((index, option)) = option {
                let label = if option.archived {
                    format!("{} · {}", option.name, i18n.__("选项已归档"))
                } else {
                    option.name.clone()
                };
                (format!("option:{id}"), label, None, index)
            } else {
                ("missing".into(), i18n.__("选项已不存在").into(), None, usize::MAX - 1)
            }
        }
        (PropertyKind::Checkbox, Some(PropertyValue::Checkbox(checked))) => {
            let label = i18n.__(if *checked { "已勾选" } else { "未勾选" });
            (format!("checkbox:{checked}"), label.into(), None, usize::from(!*checked))
        }
        _ => ("unset".into(), i18n.__("未设置").into(), None, usize::MAX),
    }
}

fn assignee_label<'a>(display: &'a DisplayView<'_>, i18n: I18n, assignee: &'a str) -> &'a str {
    if assignee == vw_api_transport::id::DEFAULT_USER_ID {
        i18n.__("本地用户")
    } else {
        display.agent_labels.get(assignee).copied().unwrap_or(assignee)
    }
}

pub(super) fn table_entries<'a>(
    tasks: &[&'a Task],
    parents: &HashMap<String, String>,
    hierarchy: bool,
) -> Vec<Entry<'a>> {
    if !hierarchy {
        return tasks.iter().map(|&task| Entry { task, root: task, depth: 0 }).collect();
    }
    let visible: HashMap<_, _> = tasks.iter().map(|&task| (task.id.as_str(), task)).collect();
    let mut children = HashMap::<&str, Vec<&Task>>::new();
    let mut roots = Vec::new();
    for &task in tasks {
        match parents.get(&task.id) {
            Some(parent) if visible.contains_key(parent.as_str()) => {
                children.entry(parent).or_default().push(task);
            }
            _ => roots.push(task),
        }
    }
    let mut seen = HashSet::new();
    let mut entries = Vec::with_capacity(tasks.len());
    for candidate in roots.into_iter().chain(tasks.iter().copied()) {
        if seen.contains(candidate.id.as_str()) {
            continue;
        }
        let root = visible_root(candidate, parents, &visible);
        let mut pending = vec![(root, 0_usize)];
        while let Some((task, depth)) = pending.pop() {
            if !seen.insert(task.id.as_str()) {
                continue;
            }
            entries.push(Entry { task, root, depth });
            if let Some(branch) = children.get(task.id.as_str()) {
                pending.extend(branch.iter().rev().map(|&child| (child, depth.saturating_add(1))));
            }
        }
    }
    entries
}

fn visible_root<'a>(
    mut task: &'a Task,
    parents: &HashMap<String, String>,
    visible: &HashMap<&str, &'a Task>,
) -> &'a Task {
    let mut seen = HashSet::new();
    while seen.insert(task.id.as_str()) {
        let Some(&parent) = parents.get(&task.id).and_then(|id| visible.get(id.as_str())) else {
            break;
        };
        task = parent;
    }
    task
}

fn task_row<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    app: &BoardView<'a, M>,
    display: &DisplayView<'a>,
    columns: &[TableColumn],
    fields: &[&'a Property],
    entry: Entry<'a>,
    i18n: I18n,
) -> Element<'a, M> {
    let task = entry.task;
    let selectable = app.task_selectable(task);
    let show_actions =
        !display.list_bulk_pending && display.table_hovered_row == Some(task.id.as_str());
    let renaming = display.table_renaming_row == Some(task.id.as_str());
    let editor = list_bulk::cell_editor(app);
    let actions: Option<Element<'a, M>> = selectable.then(|| {
        let add_child = show_actions.then(|| {
            row_action(
                Icon::Plus,
                i18n.__("创建子任务"),
                TaskBoardMessage::CreateTaskChild(task.id.clone()),
            )
        });
        // The rename popup needs its anchor when the pointer leaves the task row.
        let rename = editor.filter(|_| show_actions || renaming).map(|editor| {
            editor(
                task,
                ListBulkPicker::Title,
                row_action_icon(Icon::Pencil).into(),
                Length::Shrink,
            )
        });
        row![
            container(row![].extend(add_child)).center_x(TITLE_ACTION_WIDTH),
            container(row![].extend(rename)).center_x(TITLE_ACTION_WIDTH),
        ]
        .spacing(2)
        .align_y(Alignment::Center)
        .into()
    });
    let headline = row![
        Space::new().width(entry.depth.min(7) as f32 * 14.0),
        container(task_row_title(task, i18n)).width(Length::Fill),
    ]
    .align_y(Alignment::Center);
    let title = row![task_row_button(app.task_open_message(task), headline.into())]
        .extend(actions)
        .align_y(Alignment::Center);
    let properties = columns.iter().copied().map(|column| {
        let value = column_value(app, display, task, i18n, column);
        let picker = match column {
            TableColumn::TaskType => Some(ListBulkPicker::TaskType),
            TableColumn::Status => Some(ListBulkPicker::Status),
            TableColumn::Priority => Some(ListBulkPicker::Priority),
            TableColumn::Assignee => Some(ListBulkPicker::Assignee),
            TableColumn::Labels => Some(ListBulkPicker::Labels),
            TableColumn::StartDate => Some(ListBulkPicker::StartCalendar),
            TableColumn::DueDate => Some(ListBulkPicker::DueDate),
            TableColumn::Resolution => Some(ListBulkPicker::Flag(TaskFlag::Resolution)),
            TableColumn::Archive => Some(ListBulkPicker::Flag(TaskFlag::Archive)),
            _ => None,
        };
        let value = match (editor, picker) {
            (Some(editor), Some(picker)) if picker.can_edit_cell(task) => {
                editor(task, picker, value, Length::Fill)
            }
            _ => task_row_button(app.task_open_message(task), value),
        };
        cell(value, column_width(column), false)
    });
    let custom = fields.iter().map(|field| {
        let label = task.properties.get(&field.id).map_or_else(
            || i18n.__("未设置").to_owned(),
            |value| task_property_value_label(i18n, Some(field), value),
        );
        let value = value_text(label);
        let picker = ListBulkPicker::Property(field.id.clone());
        let value = match editor {
            Some(editor) if picker.can_edit_cell(task) => editor(task, picker, value, Length::Fill),
            _ => value,
        };
        cell(value, PROPERTY_WIDTH, false)
    });
    let details = row![cell(title, TITLE_WIDTH, false)].extend(properties).extend(custom);
    let details = task_row_with_menu(app, task, details.into());
    let selected = selectable && app.task_board_selected_tasks.contains(&task.id);
    let selection = list_bulk::selection_control(
        i18n,
        selectable.then(|| task.id.clone()).into_iter().collect(),
        usize::from(selected),
        display.list_bulk_pending,
        false,
    );
    let row = container(
        row![cell(selection, SELECTION_WIDTH, false), details]
            .width(Length::Fill)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .style(move |theme: &Theme| container::Style {
        background: selected.then(|| theme.palette().primary.scale_alpha(0.11).into()),
        ..Default::default()
    });
    if selectable {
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
    } else {
        row.into()
    }
}

fn row_action_icon(icon: Icon) -> svg::Svg<'static> {
    icon_svg(icon, 14.0).style(|theme, _| svg::Style {
        color: Some(if is_dark_theme(theme) { Color::WHITE } else { theme.palette().text }),
    })
}

fn row_action<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    icon: Icon,
    label: &'static str,
    message: TaskBoardMessage,
) -> Element<'a, M> {
    let trigger = button(row_action_icon(icon))
        .padding([4, 6])
        .style(icon_btn_style)
        .on_press(M::from(message));
    let tip = container(text(label).size(12)).padding([6, 10]).style(icon_btn_tooltip_style);
    tooltip(trigger, tip, tooltip::Position::Top).gap(6).into()
}

fn column_value<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    app: &BoardView<'a, M>,
    display: &DisplayView<'a>,
    task: &'a Task,
    i18n: I18n,
    column: TableColumn,
) -> Element<'a, M> {
    let date = |value: Option<&str>| {
        value.map(str::trim).filter(|value| !value.is_empty()).unwrap_or("—").to_owned()
    };
    match column {
        TableColumn::Number => text(&task.id)
            .size(11)
            .style(settings_muted_text_style)
            .wrapping(text::Wrapping::None)
            .into(),
        TableColumn::TaskType => task_type::badge(i18n, task.task_type),
        TableColumn::Status => {
            status_field(task.status, super::super::task_status_label(app, task.status), false)
        }
        TableColumn::Priority => task_priority_badge(i18n, task.priority),
        TableColumn::Assignee if !task.assignee.trim().is_empty() => {
            value_text(assignee_label(display, i18n, task.assignee.trim()).to_owned())
        }
        TableColumn::Assignee => value_text("—".to_owned()),
        TableColumn::Labels => {
            let mut labels =
                app.task_labels.iter().filter(|label| task.label_ids.contains(&label.id));
            let first = labels.next();
            if first.is_none() {
                return value_text("—".to_owned());
            }
            row(first.into_iter().chain(labels).map(task_label_badge))
                .spacing(4)
                .align_y(Alignment::Center)
                .into()
        }
        TableColumn::Project => {
            value_text(display.project_label.as_deref().unwrap_or("—").to_owned())
        }
        TableColumn::StartDate => value_text(date(task.start_date.as_deref())),
        TableColumn::DueDate => value_text(date(task.due_date.as_deref())),
        TableColumn::Resolution => task_flag_badge(i18n, TaskFlag::Resolution, task),
        TableColumn::Archive => task_flag_badge(i18n, TaskFlag::Archive, task),
        TableColumn::Created => value_text(match task.created_at_ms {
            0 => "—".into(),
            time => format_chat_time_label(time),
        }),
        TableColumn::Updated => value_text(match updated_at(task) {
            0 => "—".to_owned(),
            time => format_chat_time_label(time),
        }),
        TableColumn::SubtaskProgress => value_text(super::subtask_progress(app, &task.id)
            .map_or_else(|| "—".into(), |(done, total)| format!("{done}/{total}"))),
        TableColumn::PullRequest => {
            let count = task.pull_requests.iter().filter(|link| !link.trim().is_empty()).count();
            value_text(if count == 0 { "—".into() } else { count.to_string() })
        }
        TableColumn::Creator => value_text(task.created_by.as_deref().filter(|id| !id.is_empty())
            .map_or("—", |id| assignee_label(display, i18n, id)).to_owned()),
    }
}

fn value_text<'a, M: 'a>(value: String) -> Element<'a, M> {
    SingleLineLabel::new(value, 12.0).shrink().into()
}

fn column_width(column: TableColumn) -> u32 {
    match column {
        TableColumn::Resolution => 154,
        TableColumn::Number | TableColumn::Archive => 94,
        TableColumn::TaskType => 156,
        TableColumn::Status | TableColumn::Assignee | TableColumn::Creator => 120,
        TableColumn::Priority => 134,
        TableColumn::Labels => 156,
        TableColumn::Project => 142,
        TableColumn::StartDate | TableColumn::DueDate => 108,
        TableColumn::Created | TableColumn::Updated => 122,
        TableColumn::SubtaskProgress | TableColumn::PullRequest => 110,
    }
}

fn cell<'a, M: 'a>(value: impl Into<Element<'a, M>>, width: u32, header: bool) -> Element<'a, M> {
    container(value)
        .width(width)
        .height(ROW_HEIGHT)
        .padding([0, 10])
        .align_y(Alignment::Center)
        .clip(true)
        .style(move |theme: &Theme| container::Style {
            background: header.then(|| theme.palette().text.scale_alpha(0.045).into()),
            border: Border {
                color: theme.palette().text.scale_alpha(0.11),
                width: 0.5,
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
}

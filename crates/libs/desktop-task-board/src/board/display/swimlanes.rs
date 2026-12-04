use super::super::{
    BoardView, SwimlaneCardContext, build_swimlane_card, columns_with_archived, now_ms, task_title,
    task_title_color,
};
use super::{
    COLUMN_GAP, COLUMN_WIDTH, DisplayView, assignee_label, empty, group_button, scrollbar,
    status_heading, strong, well_style,
};
use crate::message::TaskBoardMessage;
use crate::work_views::{KanbanGrouping, LaneGrouping, WorkDisplay, WorkDisplayGroup};
use desktop_i18n::I18n;
use desktop_task_model::{TASK_AGENT_MAIN, Task, TaskStatus, normalize_task_acp_agent_input};
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::settings_muted_text_style;
use iced::widget::{column, container, mouse_area, row, scrollable, text};
use iced::{Alignment, Element, Length};
use std::collections::{BTreeMap, HashMap};

pub(super) fn view<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    app: &BoardView<'a, M>,
    display: &DisplayView<'a>,
    tasks: &[&'a Task],
    status_order: &HashMap<TaskStatus, usize>,
) -> Element<'a, M> {
    let options = &display.options;
    let tasks = tasks
        .iter()
        .copied()
        .filter(|task| !options.hidden_statuses.contains(&task.status))
        .collect::<Vec<_>>();
    if tasks.is_empty() {
        return empty(app.desktop_locale);
    }

    let i18n = I18n::new(app.desktop_locale);
    let parent_titles = if options.lane_grouping == LaneGrouping::ParentTask {
        app.task_board_tasks
            .iter()
            .filter(|task| !task.deleted)
            .map(|task| (task.id.as_str(), task))
            .collect()
    } else {
        HashMap::new()
    };
    let mut lanes = BTreeMap::<_, Vec<_>>::new();
    let mut counts = HashMap::<_, usize>::new();
    let mut dragging = None;
    for &task in &tasks {
        let (id, label) = lane_identity(display, app.task_parent_ids, &parent_titles, task, i18n);
        if !task.archived
            && status_order.contains_key(&task.status)
            && app.task_board_dragging.as_ref().is_some_and(|(dragged_id, source)| {
                dragged_id == &task.id && *source == task.status
            })
        {
            dragging = Some((task.id.as_str(), task.status, id.clone()));
        }
        lanes.entry((label, id)).or_default().push(task);
        *counts.entry(task.status).or_default() += 1;
    }

    let columns = columns_with_archived(app, &tasks)
        .into_iter()
        .filter(|column| {
            !options.hidden_statuses.contains(&column.status)
                && (counts.contains_key(&column.status)
                    || (!display.status_filtered
                        && (!options.hide_empty_statuses || dragging.is_some())))
        })
        .collect::<Vec<_>>();
    let mut headings = row![].spacing(COLUMN_GAP);
    for column in &columns {
        let label = if matches!(column.status, TaskStatus::Custom(_)) {
            column.label.clone()
        } else {
            i18n.__(&column.label).to_owned()
        };
        headings = headings.push(
            container(status_heading(
                column.status,
                label,
                counts.get(&column.status).copied().unwrap_or(0),
            ))
            .width(COLUMN_WIDTH)
            .padding([8, 10])
            .style(|theme| well_style(theme, false))
            .clip(true),
        );
    }

    let card_options = WorkDisplay { kanban_grouping: KanbanGrouping::Status, ..options.clone() };
    let card_context = SwimlaneCardContext {
        project_label: display.project_label.as_deref(),
        task_properties: display.task_properties,
    };
    let now = now_ms();
    let width =
        COLUMN_WIDTH * columns.len() as f32 + COLUMN_GAP * columns.len().saturating_sub(1) as f32;
    let mut board = column![headings].width(width).spacing(8);
    for ((label, id), members) in lanes {
        let group = WorkDisplayGroup::Lane(options.lane_grouping, id.clone());
        let collapsed = display.collapsed.contains(&group);
        let title_color = parent_titles.get(id.as_str()).and_then(|task| task_title_color(task));
        board = board.push(group_button(
            row![
                SingleLineLabel::new(label, 13.0).font(strong()).color_maybe(title_color).shrink(),
                text(members.len().to_string()).size(12).style(settings_muted_text_style),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into(),
            group,
            collapsed,
        ));
        if collapsed {
            continue;
        }

        let mut cells = row![].spacing(COLUMN_GAP);
        for status_column in &columns {
            let status = status_column.status;
            let target = status != TaskStatus::Archived
                && status_order.contains_key(&status)
                && dragging.as_ref().is_some_and(|(_, from, lane)| *from != status && lane == &id);
            let mut members_in_status =
                members.iter().copied().filter(|task| task.status == status).peekable();
            let cards = if members_in_status.peek().is_none() {
                column![empty(app.desktop_locale)]
            } else {
                column(members_in_status.map(|task| {
                    build_swimlane_card(
                        app,
                        task,
                        status,
                        dragging.as_ref().is_some_and(|(id, _, _)| *id == task.id.as_str()),
                        app.task_board_dragging.is_some(),
                        app.cursor_position,
                        (*app.task_board_context_menu).clone(),
                        now,
                        &card_options,
                        &card_context,
                    )
                }))
            };
            // 滚动区按内容测量泳道高度，整行状态格都用 Fill 会被压成零高。
            let cell = container(cards.spacing(7).width(Length::Fill))
                .width(COLUMN_WIDTH)
                .height(Length::Shrink)
                .padding(8)
                .style(move |theme| well_style(theme, target));
            let cell: Element<'_, M> = if target {
                mouse_area(cell)
                    .on_release(M::from(TaskBoardMessage::DropOnStatus {
                        to_status: status,
                        insert_index: None,
                    }))
                    .into()
            } else {
                cell.into()
            };
            cells = cells.push(cell);
        }
        board = board.push(cells);
    }
    scrollable(container(board).padding([0, 7]))
        .direction(scrollable::Direction::Both { vertical: scrollbar(), horizontal: scrollbar() })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn lane_identity(
    display: &DisplayView<'_>,
    parents: &HashMap<String, String>,
    parent_tasks: &HashMap<&str, &Task>,
    task: &Task,
    i18n: I18n,
) -> (String, String) {
    match display.options.lane_grouping {
        LaneGrouping::Assignee => {
            let name = task.assignee.trim();
            (name.to_owned(), assignee_label(name, i18n).to_owned())
        }
        LaneGrouping::Agent => {
            if let Some(acp) = task.acp_agent.as_deref().and_then(normalize_task_acp_agent_input) {
                return (format!("acp:{acp}"), crate::draft::task_acp_agent_label(Some(&acp)));
            }
            let agent =
                task.agent.as_deref().filter(|agent| !agent.is_empty()).unwrap_or(TASK_AGENT_MAIN);
            let label = display
                .agent_labels
                .get(agent)
                .copied()
                .filter(|label| !label.is_empty())
                .unwrap_or(agent);
            (format!("builtin:{agent}"), label.to_owned())
        }
        LaneGrouping::ParentTask => {
            let parent_id = parents
                .get(&task.id)
                .filter(|&parent_id| !parent_id.is_empty() && parent_id != &task.id);
            if let Some(parent_id) = parent_id {
                let label = parent_tasks
                    .get(parent_id.as_str())
                    .map_or_else(|| parent_id.clone(), |parent| task_title(parent));
                (parent_id.clone(), label)
            } else {
                (String::new(), i18n.__("无父任务").to_owned())
            }
        }
        LaneGrouping::Project => (
            "project".to_owned(),
            display.project_label.as_deref().unwrap_or_else(|| i18n.__("无项目")).to_owned(),
        ),
    }
}

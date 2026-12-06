use super::super::style::navigation_button;
use super::{
    TextBlock, discussion, display_author, event, heading, icon, muted, property_rows,
    quiet_action, subscription, time_tracking,
};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::{App, Message};
use chrono::{DateTime, Local, NaiveDate};
use desktop_assets::assets::Icon;
use desktop_task_board::board::task_status_marker;
use desktop_task_board::detail::{ActivityTab, Event};
use desktop_task_board::helpers::execution::truncate_for_ui;
use desktop_task_board::helpers::log_changes;
use desktop_task_model::{Task, TaskLogEntry, TaskStatus, TaskWorkflow};
use desktop_ui_controls::system_settings_common::{settings_divider, settings_error_banner};
use iced::widget::{button, column, container, keyed_column, row, text};
use iced::{Alignment, Element, Length};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use vw_api_agent_scheduler::{
    AgentSchedulerTaskCommentDto as Comment, AgentSchedulerTaskDetailActivity as Activity,
    AgentSchedulerTaskExecutionDto,
    AgentSchedulerTaskWorkLog as WorkLog,
};

#[cfg(test)]
#[path = "activity_tests.rs"]
mod tests;

enum Entry<'a> {
    Created { at: u64, author: Option<&'a str> },
    Log { index: usize, log: &'a TaskLogEntry },
    Execution(&'a AgentSchedulerTaskExecutionDto),
    Note(&'a Comment),
    WorkLog(&'a WorkLog),
}

impl Entry<'_> {
    fn timestamp(&self) -> u64 {
        match self {
            Self::Created { at, .. } => *at,
            Self::Log { log, .. } => log.timestamp_ms,
            Self::Execution(run) => u64::try_from(run.started_at_ms.0).unwrap_or_default(),
            Self::Note(comment) => u64::try_from(comment.created_at_ms.0).unwrap_or_default(),
            Self::WorkLog(log) => u64::try_from(log.created_at_ms.0).unwrap_or_default(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum EntryKey {
    Created,
    Log(usize),
    Execution(u64),
    Thread(u64),
    Note(u64),
    WorkLog(u64),
    Day(Option<NaiveDate>),
}

fn entry_id_key(id: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    id.hash(&mut hasher);
    hasher.finish()
}

pub(super) fn view<'a>(
    app: &'a App,
    i18n: I18n,
    task: &'a Task,
    workflow: Option<&TaskWorkflow>,
) -> Element<'a, Message> {
    let state = &app.task_board.detail;
    let tab = state.activity_tab;
    let activity_feed = tab == ActivityTab::Activity;
    let newest_first = state.activity_newest_first.unwrap_or(activity_feed);
    let detail = state.data.as_ref();
    let editable = !task.archived && !task.deleted && !state.write_pending() && detail.is_some();
    let comments =
        detail.map(|detail| detail.collaboration.comments.as_slice()).unwrap_or_default();
    let mut entries = Vec::new();

    if matches!(tab, ActivityTab::All | ActivityTab::Changes | ActivityTab::Activity) {
        let at = detail
            .and_then(|detail| u64::try_from(detail.created_at_ms.0).ok())
            .unwrap_or(task.created_at_ms);
        let author =
            detail.and_then(|detail| detail.created_by.as_deref()).or(task.created_by.as_deref());
        entries.push(Entry::Created { at, author });

        let recent_logs_start = task.logs.len().saturating_sub(30);
        entries.extend(task.logs.iter().enumerate().filter_map(|(index, log)| {
            let activity = log.field_changes.as_ref().and_then(|change| change.details.activity.as_ref());
            if tab != ActivityTab::Changes && match activity {
                Some(Activity::CommentPosted { comment_id, .. }) => {
                    comments.iter().any(|comment| &comment.id == comment_id && !comment.deleted)
                }
                Some(Activity::WorkLogAdded { work_log_id }) => detail.is_some_and(|detail| {
                    detail.collaboration.time_tracking.work_logs.iter().any(|log| &log.id == work_log_id)
                }),
                _ => false,
            } {
                return None;
            }
            let recent_activity = tab != ActivityTab::Changes && index >= recent_logs_start;
            (recent_activity
                || log.title_change.is_some()
                || log.field_changes.is_some()
                || status_change(log).is_some())
            .then_some(Entry::Log { index, log })
        }));
    }
    if matches!(tab, ActivityTab::All | ActivityTab::Activity)
        && crate::app::subagents::execution::log_scope_matches(app)
        && app.task_board.task_board_viewing_logs.as_ref().is_some_and(|current| current.id == task.id)
    {
        entries.extend(app.task_board.execution_sessions.runs.iter().map(Entry::Execution));
    }

    let mut replies = HashMap::<&str, Vec<&Comment>>::new();
    match tab {
        ActivityTab::All | ActivityTab::Notes => {
            for comment in comments.iter().filter(|comment| !comment.deleted) {
                if let Some(parent) = comment.reply_to.as_deref() {
                    replies.entry(parent).or_default().push(comment);
                }
            }
            entries.extend(
                comments
                    .iter()
                    .filter(|comment| {
                        comment.reply_to.is_none()
                            && (!comment.deleted || replies.contains_key(comment.id.as_str()))
                    })
                    .map(Entry::Note),
            );
        }
        ActivityTab::Activity => {
            entries.extend(comments.iter().filter(|comment| !comment.deleted).map(Entry::Note));
        }
        ActivityTab::Changes | ActivityTab::WorkLog => {}
    }
    if let Some(detail) = detail
        && matches!(tab, ActivityTab::All | ActivityTab::WorkLog | ActivityTab::Activity)
    {
        entries.extend(detail.collaboration.time_tracking.work_logs.iter().map(Entry::WorkLog));
    }

    entries.sort_by_key(Entry::timestamp);
    if newest_first {
        entries.reverse();
    }

    let today = Local::now().date_naive();
    let mut last_day = None;
    let selection = TextBlock::default();
    let mut order = DefaultHasher::new();
    // Iced diffs keyed children directly, even when their widget types change.
    // A column keeps each entry root stable and checks the tag of its content.
    let mut timeline = keyed_column([]).spacing(6).width(Length::Fill);
    for entry in &entries {
        let timestamp = entry.timestamp();
        if activity_feed {
            let day = local_date(timestamp);
            if last_day != Some(day) {
                let heading = day_heading(i18n, &selection, today, day);
                timeline = timeline.push(EntryKey::Day(day), column![heading]);
                last_day = Some(day);
            }
        }

        let (key, body) = match *entry {
            Entry::Created { author, .. } => {
                (EntryKey::Created, creation_row(app, i18n, &selection, author, timestamp))
            }
            Entry::Log { index, log } => {
                (EntryKey::Log(index), log_row(i18n, &selection, workflow, log))
            }
            Entry::Execution(run) => (
                EntryKey::Execution(entry_id_key(&run.run_id)),
                execution_link(i18n, &task.id, &run.run_id, timestamp),
            ),
            Entry::Note(comment) if activity_feed => (
                EntryKey::Note(entry_id_key(&comment.id)),
                discussion::activity_entry(i18n, state, comment, &selection),
            ),
            Entry::Note(comment) => (
                EntryKey::Thread(entry_id_key(&comment.id)),
                discussion::thread(
                    app,
                    i18n,
                    task,
                    comment,
                    replies.get(comment.id.as_str()).map(Vec::as_slice).unwrap_or_default(),
                    &selection,
                ),
            ),
            Entry::WorkLog(log) => (
                EntryKey::WorkLog(entry_id_key(&log.id)),
                time_tracking::entry(i18n, log, task, state, &selection),
            ),
        };
        key.hash(&mut order);
        timeline = timeline.push(key, column![body]);
    }

    let header = row![heading(i18n.__("动态"), 16).width(Length::Fill)]
        .extend(
            (app.task_board.detail_sidebar.collapsed || state.properties_collapsed)
                .then(|| subscription::toggle(app, task, i18n))
                .flatten(),
        )
        .spacing(8)
        .align_y(Alignment::Center);
    let status = if state.load_failed {
        Some(settings_error_banner(i18n.__("无法加载任务详情，请刷新后重试。")))
    } else if detail.is_none() {
        Some(muted(i18n.__("正在加载任务详情…")).into())
    } else if entries.is_empty() {
        Some(
            muted(i18n.__(if tab == ActivityTab::WorkLog {
                "暂无工作日志"
            } else {
                "暂无备注"
            }))
            .into(),
        )
    } else {
        None
    };

    column![header, tab_bar(i18n, tab, newest_first), settings_divider()]
        .extend(
            (tab == ActivityTab::WorkLog && !task.archived && !task.deleted && detail.is_some())
                .then(|| time_tracking::add_button(i18n, editable)),
        )
        .extend(status)
        .push(keyed_column([((tab, newest_first, order.finish()), selection.view(i18n, timeline))]))
        .spacing(10)
        .width(Length::Fill)
        .into()
}

fn execution_link(
    i18n: I18n,
    task_id: &str,
    run_id: &str,
    timestamp: u64,
) -> Element<'static, Message> {
    let open = TaskBoardMessage::ExecutionSessions(
        desktop_task_board::execution_sessions::Event::OpenFromHistory {
            task_id: task_id.to_owned(),
            run_id: run_id.to_owned(),
        },
    );
    row![
        button(
            row![icon(Icon::Link), text(i18n.__("查看本次执行日志")).size(13)]
                .spacing(7).align_y(Alignment::Center)
        )
        .padding([5, 7])
        .style(quiet_action)
        .on_press(open.into()),
        iced::widget::Space::new().width(Length::Fill),
        muted(time_label(i18n, timestamp)),
    ].spacing(7).padding([0, 7]).align_y(Alignment::Center).into()
}

fn tab_bar(i18n: I18n, selected: ActivityTab, newest_first: bool) -> Element<'static, Message> {
    let tabs = row([
        (ActivityTab::All, "所有"),
        (ActivityTab::Notes, "备注"),
        (ActivityTab::WorkLog, "工作日志"),
        (ActivityTab::Changes, "改动记录"),
        (ActivityTab::Activity, "活动"),
    ]
    .map(|(tab, label)| {
        button(text(i18n.__(label)).size(13))
            .padding([6, 10])
            .style(move |theme, status| navigation_button(theme, status, tab == selected))
            .on_press(event(Event::SelectActivityTab(tab)))
            .into()
    }))
    .spacing(4)
    .width(Length::Fill)
    .wrap();
    let sort = discussion::with_tooltip(
        button(icon(if newest_first { Icon::ArrowDown } else { Icon::ArrowUp }))
            .padding(7)
            .style(quiet_action)
            .on_press(event(Event::SetActivityNewestFirst(!newest_first))),
        i18n.__(if newest_first { "最早优先" } else { "最新优先" }),
    );

    row![tabs, sort].spacing(4).align_y(Alignment::Center).width(Length::Fill).into()
}

fn local_date(timestamp: u64) -> Option<NaiveDate> {
    let millis = i64::try_from(timestamp).ok().filter(|&millis| millis > 0)?;
    DateTime::from_timestamp_millis(millis).map(|time| time.with_timezone(&Local).date_naive())
}

fn day_heading(
    i18n: I18n,
    selection: &TextBlock,
    today: NaiveDate,
    day: Option<NaiveDate>,
) -> Element<'static, Message> {
    let label = match day {
        Some(day) if day == today => i18n.__("今天").to_owned(),
        Some(day) if today.pred_opt() == Some(day) => i18n.__("昨天").to_owned(),
        Some(day) => day.format("%Y-%m-%d").to_string(),
        None => i18n.__("未知时间").to_owned(),
    };
    column![
        container(selection.row().muted(label, 12.0, Length::Shrink)).padding([5, 7]),
        settings_divider()
    ]
    .width(Length::Fill)
    .into()
}

pub(in crate::app::views::task_board) fn status_change(
    log: &TaskLogEntry,
) -> Option<(TaskStatus, TaskStatus)> {
    let (from, to) = (log.status_from?, log.status_to?);
    (from != to).then_some((from, to))
}

fn creation_row(
    app: &App,
    i18n: I18n,
    selection: &TextBlock,
    author: Option<&str>,
    timestamp: u64,
) -> Element<'static, Message> {
    let (lead, message) = match author.filter(|author| !author.trim().is_empty()) {
        Some(author) => (
            property_rows::assignee_avatar(app, i18n, author),
            i18n.format("%s 创建了任务", &[display_author(i18n, author).to_owned().into()])
                .expect("valid task creation message"),
        ),
        None => (icon(Icon::Clock).into(), i18n.__("任务创建").to_owned()),
    };
    event_row(i18n, selection, lead, message, timestamp)
}

fn log_row(
    i18n: I18n,
    selection: &TextBlock,
    workflow: Option<&TaskWorkflow>,
    log: &TaskLogEntry,
) -> Element<'static, Message> {
    if let Some(changes) = &log.field_changes {
        let author = display_author(i18n, &changes.details.author);
        let summary = log_changes::summary(i18n, &changes.details);
        return event_row(
            i18n,
            selection,
            icon(Icon::Journals).into(),
            format!("{author} · {summary}"),
            log.timestamp_ms,
        );
    }

    let change = status_change(log);
    let transition = change.map(|(from, to)| {
        let label = |status| property_rows::workflow_status_label(i18n, status, workflow);
        (label(from), label(to))
    });
    let message = desktop_task_model::i18n::log_message_with_transition(i18n, log, transition);
    let message = if log.title_change.is_none() && change.is_none() {
        truncate_for_ui(&message, 1000)
    } else {
        message
    };
    let lead = log
        .status_to
        .filter(|to| log.status_from != Some(*to))
        .map_or_else(|| Element::from(icon(Icon::Journals)), task_status_marker);
    event_row(i18n, selection, lead, message, log.timestamp_ms)
}

fn event_row(
    i18n: I18n,
    selection: &TextBlock,
    lead: Element<'static, Message>,
    message: String,
    timestamp: u64,
) -> Element<'static, Message> {
    let selected = selection.row();
    row![
        container(lead).center_x(22),
        selected.muted(message, 13.0, Length::Fill),
        selected.muted(time_label(i18n, timestamp), 12.0, Length::Shrink),
    ]
    .spacing(7)
    .padding([5, 7])
    .width(Length::Fill)
    .align_y(Alignment::Center)
    .into()
}

pub(in crate::app::views::task_board) fn time_label(i18n: I18n, timestamp: u64) -> String {
    if timestamp == 0 {
        return "—".to_owned();
    }
    let bucket = crate::app::components::chat_panel::utils::relative_time_bucket(
        timestamp,
        runtime_time::now_ms(),
    );
    desktop_i18n::chat::relative_time(i18n, bucket)
}

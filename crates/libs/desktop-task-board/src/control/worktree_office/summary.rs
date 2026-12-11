use std::collections::HashMap;

use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_task_executor::executor::state::WorktreePoolSnapshot;
use desktop_task_model::default_task_workflow_statuses;
use desktop_ui_controls::system_settings_common::{icon_svg, settings_muted_text_style};
use iced::widget::{Space, column, container, row, svg, text};
use iced::{Alignment, Element, Length};
use vw_api_task::TaskPoolWorkflowStatusCategoryDto as Category;

use crate::control::ControlView;
use crate::message::TaskBoardMessage as Message;

use super::{HEADING_FONT, Tone, feature_style, grid, panel_style, status_dot};

pub(super) fn worktree_summary<'a>(
    i18n: I18n,
    width: f32,
    snapshot: &WorktreePoolSnapshot,
) -> Element<'a, Message> {
    let mut counts =
        vec![("空闲", snapshot.idle_count, Tone::Green), ("占用", snapshot.busy_count, Tone::Blue)];
    let pending_count = snapshot.tainted_count + snapshot.recycling_count + snapshot.dead_count;
    if pending_count > 0 {
        counts.push(("待处理", pending_count, Tone::Red));
    }
    let columns = if width >= 390.0 { counts.len() } else { 2 };
    let cells = counts
        .iter()
        .map(|&(label, count, tone)| metric(i18n.__(label), count, tone, 28))
        .collect();

    // 将占比换算成布局支持的整数权重。
    let total = counts.iter().map(|(_, count, _)| *count as f64).sum::<f64>();
    let mut capacity = row![].spacing(3).width(Length::Fill);
    for (_, count, tone) in counts.into_iter().filter(|(_, count, _)| *count > 0) {
        let portion = ((count as f64 / total * 1000.0).round() as u16).max(1);
        capacity = capacity.push(
            container(Space::new().width(Length::Fill).height(4))
                .width(Length::FillPortion(portion))
                .style(move |theme| {
                    container::Style::default()
                        .background(tone.color(theme))
                        .border(iced::border::rounded(2))
                }),
        );
    }

    container(
        column![
            heading(i18n.__("工位概览"), Icon::HddNetwork),
            grid(cells, columns),
            (total > 0.0).then_some(capacity),
        ]
        .spacing(12),
    )
    .padding(16)
    .width(Length::Fill)
    .style(|theme| feature_style(theme, Tone::Blue))
    .into()
}

pub(super) fn task_progress_counts(app: &ControlView<'_>) -> HashMap<Category, usize> {
    let workflow = app.task_board_settings.workflow();
    let mut counts = HashMap::new();
    for task in app.task_board_tasks.iter().filter(|task| !task.deleted && !task.archived) {
        let role = workflow
            .as_ref()
            .and_then(|workflow| workflow.status_role(task.status))
            .or_else(|| {
                default_task_workflow_statuses()
                    .iter()
                    .find(|definition| definition.status == task.status)
                    .map(|definition| definition.role)
            });
        if let Some(role) = role {
            *counts.entry(role.progress_category()).or_default() += 1;
        }
    }
    counts
}

pub(super) fn task_summary<'a>(i18n: I18n, app: &ControlView<'_>) -> Element<'a, Message> {
    let counts = task_progress_counts(app);
    let closed = i18n.__("已关闭（工作流状态）").trim_end_matches("（工作流状态）");
    let cells = [
        (Category::Unstarted, i18n.__("未开始"), Tone::Muted),
        (Category::Started, i18n.__("已开始"), Tone::Blue),
        (Category::Done, i18n.__("已完成"), Tone::Green),
        (Category::Closed, closed, Tone::Amber),
    ]
    .into_iter()
    .map(|(category, label, tone)| {
        metric(label, counts.get(&category).copied().unwrap_or_default(), tone, 19)
    })
    .collect();
    let columns = if app.viewport_width >= 460.0 { 4 } else { 2 };
    container(
        column![heading(i18n.__("任务概览"), Icon::ListTask), grid(cells, columns)].spacing(10),
    )
    .padding(16)
    .width(Length::Fill)
    .style(panel_style)
    .into()
}

pub(super) fn heading<'a>(label: &'static str, icon: Icon) -> Element<'a, Message> {
    row![
        icon_svg(icon, 16.0).style(|theme, _| svg::Style { color: Some(Tone::Blue.color(theme)) }),
        text(label).size(16).font(HEADING_FONT),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

fn metric<'a>(label: &'static str, value: usize, tone: Tone, size: u32) -> Element<'a, Message> {
    column![
        text(value.to_string()).size(size).font(HEADING_FONT),
        row![
            container(status_dot(tone)).padding([4, 0]),
            text(label).size(12).style(settings_muted_text_style),
        ]
        .spacing(6)
    ]
    .spacing(3)
    .width(Length::FillPortion(1))
    .into()
}

use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_task_executor::executor::state::{WorktreePoolSnapshot, WorktreeState};
use desktop_task_model::TaskStatus;
use desktop_ui_controls::system_settings_common::{icon_svg, settings_muted_text_style};
use iced::widget::{Space, column, container, row, svg, text};
use iced::{Alignment, Element, Length};

use crate::control::ControlView;
use crate::message::TaskBoardMessage as Message;

use super::{
    HEADING_FONT, Tone, feature_style, grid, panel_style, status_dot, task_tone,
    visible_task_status_count, worktree_tone,
};

pub(super) fn worktree_summary<'a>(
    i18n: I18n,
    width: f32,
    snapshot: &WorktreePoolSnapshot,
) -> Element<'a, Message> {
    let counts = [
        ("空闲工位", snapshot.idle_count, WorktreeState::Idle),
        ("执行中", snapshot.busy_count, WorktreeState::Busy),
        ("待处理污染", snapshot.tainted_count, WorktreeState::Tainted),
        ("回收槽位", snapshot.recycling_count, WorktreeState::Recycling),
        ("停机槽位", snapshot.dead_count, WorktreeState::Dead),
    ];
    let cells = counts
        .iter()
        .map(|&(label, count, state)| metric(i18n.__(label), count, worktree_tone(state), 28))
        .collect();
    let columns = if width >= 620.0 {
        5
    } else if width >= 390.0 {
        3
    } else {
        2
    };

    // 将占比换算成布局支持的整数权重。
    let total = counts.iter().map(|(_, count, _)| *count as f64).sum::<f64>();
    let mut capacity = row![].spacing(3).width(Length::Fill);
    for (_, count, state) in counts.into_iter().filter(|(_, count, _)| *count > 0) {
        let portion = ((count as f64 / total * 1000.0).round() as u16).max(1);
        capacity = capacity.push(
            container(Space::new().width(Length::Fill).height(4))
                .width(Length::FillPortion(portion))
                .style(move |theme| {
                    container::Style::default()
                        .background(worktree_tone(state).color(theme))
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

pub(super) fn task_summary<'a>(i18n: I18n, app: &ControlView<'_>) -> Element<'a, Message> {
    let statuses = [
        ("任务池", TaskStatus::Pool),
        ("待执行", TaskStatus::Pending),
        ("执行中", TaskStatus::Running),
        ("暂停", TaskStatus::Paused),
        ("失败", TaskStatus::Failed),
        ("完成", TaskStatus::CodeComplete),
        ("合并", TaskStatus::PrSubmitted),
        ("已完成", TaskStatus::Completed),
    ];
    let cells = statuses
        .into_iter()
        .map(|(label, status)| {
            metric(i18n.__(label), visible_task_status_count(app, status), task_tone(status), 19)
        })
        .collect();
    let columns = if app.viewport_width >= 920.0 {
        8
    } else if app.viewport_width >= 460.0 {
        4
    } else {
        2
    };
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

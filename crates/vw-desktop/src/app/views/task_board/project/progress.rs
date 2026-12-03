use crate::app::components::system_settings_common::settings_muted_text_style;
use crate::app::i18n::I18n;
use crate::app::{App, Message};
use desktop_task_model::{StatusRole, Task, TaskWorkflow, default_task_workflow};
use iced::widget::{Space, column, container, responsive, row, text};
use iced::{Alignment, Color, Element, Length, Theme, border};

const BAR_HEIGHT: f32 = 7.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Completed,
    Started,
    Unstarted,
}

impl Stage {
    const ALL: [Self; 3] = [Self::Completed, Self::Started, Self::Unstarted];

    fn label(self) -> &'static str {
        match self {
            Self::Completed => "已完成",
            Self::Started => "进行中",
            Self::Unstarted => "未开始",
        }
    }

    fn color(self, theme: &Theme) -> Color {
        let palette = theme.palette();
        match self {
            Self::Completed => palette.primary,
            Self::Started => palette.warning,
            Self::Unstarted => palette.text.scale_alpha(0.14),
        }
    }
}

fn stage(task: &Task, workflow: Option<&TaskWorkflow>) -> Option<Stage> {
    if task.deleted || task.archived {
        return None;
    }
    let role = workflow
        .and_then(|workflow| workflow.status_role(task.status))
        .or_else(|| default_task_workflow().status_role(task.status));
    match role {
        Some(StatusRole::Archived) => None,
        Some(StatusRole::Done) => Some(Stage::Completed),
        Some(StatusRole::Backlog | StatusRole::Queued) | None => Some(Stage::Unstarted),
        Some(_) => Some(Stage::Started),
    }
}

pub(super) fn in_scope(task: &Task, workflow: Option<&TaskWorkflow>) -> bool {
    stage(task, workflow).is_some()
}

pub(super) fn is_completed(task: &Task, workflow: Option<&TaskWorkflow>) -> bool {
    stage(task, workflow) == Some(Stage::Completed)
}

pub(super) fn view(app: &App, i18n: I18n) -> Element<'_, Message> {
    let board = &app.task_board;
    if board.task_board_loading && board.task_board_tasks.is_empty() {
        return text(i18n.__("加载中")).size(12).style(settings_muted_text_style).into();
    }
    let workflow = board.task_board_settings.workflow();
    let mut counts = [0; 3];
    for stage in board.task_board_tasks.iter().filter_map(|task| stage(task, workflow.as_ref())) {
        counts[stage as usize] += 1;
    }
    let total: usize = counts.iter().sum();
    let completed = counts[Stage::Completed as usize];
    let percent =
        if total == 0 { 0 } else { (100.0 * completed as f64 / total as f64).round() as u32 };
    let summary = if total == 0 {
        i18n.__("暂无任务").to_owned()
    } else {
        i18n.format("%u/%u 任务完成", &[completed.into(), total.into()])
            .expect("valid task progress summary")
    };
    let summary = row![
        text(format!("{percent}%")).size(20).font(super::SEMIBOLD),
        text(summary).size(12).style(settings_muted_text_style),
    ]
    .align_y(Alignment::Center)
    .spacing(7);
    let mut content = column![summary, progress_bar(counts, total)].spacing(7).width(Length::Fill);
    if total > 0 {
        let legend = row(Stage::ALL.into_iter().zip(counts).map(|(stage, count)| {
            row![
                container(Space::new().width(7).height(7)).style(move |theme| {
                    container::Style::default()
                        .background(stage.color(theme))
                        .border(border::rounded(2))
                }),
                text(i18n.__(stage.label())).size(11).style(settings_muted_text_style),
                text(count.to_string()).size(11),
            ]
            .align_y(Alignment::Center)
            .spacing(4)
            .into()
        }))
        .spacing(10)
        .wrap()
        .vertical_spacing(5);
        content = content.push(legend);
    }
    content.into()
}

fn progress_bar(mut counts: [usize; 3], total: usize) -> Element<'static, Message> {
    if total == 0 {
        counts[Stage::Unstarted as usize] = 1;
    }
    let total = total.max(1) as f32;
    let segments: Vec<_> =
        Stage::ALL.into_iter().zip(counts).filter(|(_, count)| *count > 0).collect();
    responsive(move |size| {
        let mut remaining = size.width;
        let parts = segments.iter().enumerate().map(|(index, &(stage, count))| {
            let last = index + 1 == segments.len();
            let width = if last { remaining } else { size.width * count as f32 / total };
            remaining = (remaining - width).max(0.0);
            let radius = (BAR_HEIGHT / 2.0).min(width / 2.0);
            let left = if index == 0 { radius } else { 0.0 };
            let right = if last { radius } else { 0.0 };
            container(Space::new())
                .width(width)
                .height(BAR_HEIGHT)
                .style(move |theme| {
                    container::Style::default().background(stage.color(theme)).border(
                        border::rounded(
                            border::top_left(left)
                                .bottom_left(left)
                                .top_right(right)
                                .bottom_right(right),
                        ),
                    )
                })
                .into()
        });
        row(parts).into()
    })
    .height(BAR_HEIGHT)
    .into()
}

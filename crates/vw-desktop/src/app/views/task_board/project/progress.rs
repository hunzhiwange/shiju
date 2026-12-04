use super::super::detail::property_rows;
use crate::app::components::system_settings_common::settings_muted_text_style;
use crate::app::i18n::I18n;
use crate::app::{App, Message};
use desktop_task_board::work_views::WorkProjectProgressState;
use desktop_task_model::{StatusRole, Task, TaskWorkflow, default_task_workflow};
use iced::widget::canvas::{self, Canvas, Frame, Path, Stroke};
use iced::widget::{Space, column, container, responsive, row, text};
use iced::{Alignment, Color, Element, Length, Point, Rectangle, Renderer, Theme, border, mouse};
use vw_api_agent_scheduler::{
    AgentSchedulerProjectProgressHistory, AgentSchedulerProjectProgressPoint,
};
use vw_api_transport::common::TimestampMs;

const BAR_HEIGHT: f32 = 7.0;
const CHART_HEIGHT: f32 = 96.0;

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

pub(super) fn view<'a>(
    app: &App,
    i18n: I18n,
    progress: &'a WorkProjectProgressState,
) -> Element<'a, Message> {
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
    match progress.history.as_ref() {
        Some(Ok(history)) if history.points.iter().any(|point| point.scope > 0) => {
            content = content.push(history_chart(i18n, history));
        }
        Some(Ok(_)) => {}
        Some(Err(())) if total > 0 => {
            content = content.push(note(i18n.__("进度历史暂不可用")));
        }
        None if total > 0 && progress.pending.is_some() => {
            content = content.push(note(i18n.__("正在加载进度历史…")));
        }
        _ => {}
    }
    content.into()
}

fn note(label: impl Into<String>) -> Element<'static, Message> {
    text(label.into()).size(11).style(settings_muted_text_style).into()
}

fn date_label(i18n: I18n, day: TimestampMs) -> String {
    let date = chrono::DateTime::from_timestamp_millis(day.0)
        .map(|day| day.date_naive().to_string())
        .unwrap_or_default();
    property_rows::date_label(i18n, &date)
}

fn history_chart(
    i18n: I18n,
    history: &AgentSchedulerProjectProgressHistory,
) -> Element<'_, Message> {
    let (Some(first), Some(last)) = (history.points.first(), history.points.last()) else {
        return Space::new().into();
    };
    let mut labels = row![].width(Length::Fill);
    if first.day_ms != last.day_ms {
        labels = labels.push(note(date_label(i18n, first.day_ms)));
    }
    labels = labels.push(Space::new().width(Length::Fill)).push(note(i18n.__("今天")));
    let mut chart = column![
        Canvas::new(ProgressChart(&history.points)).width(Length::Fill).height(CHART_HEIGHT),
        labels,
    ]
    .spacing(4);
    if last.scope > last.completed {
        let forecast = history.estimated_completion_day_ms.map_or_else(
            || i18n.__("近期进度不足，暂时无法预测完成日期。").to_owned(),
            |day| {
                i18n.format("按近期进度，预计 %s 完成", &[date_label(i18n, day).into()])
                    .expect("valid project completion forecast")
            },
        );
        chart = chart.push(container(note(forecast)).padding(iced::Padding::new(0.0).top(6.0)));
    }
    container(chart).padding(iced::Padding::new(0.0).top(7.0)).width(Length::Fill).into()
}

struct ProgressChart<'a>(&'a [AgentSchedulerProjectProgressPoint]);

impl canvas::Program<Message> for ProgressChart<'_> {
    type State = ();

    fn draw(
        &self,
        _: &Self::State,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        const INSET: f32 = 3.0;
        let (Some(first), Some(last)) = (self.0.first(), self.0.last()) else {
            return Vec::new();
        };
        let width = (bounds.width - 2.0 * INSET).max(0.0);
        let height = (bounds.height - 2.0 * INSET).max(0.0);
        let max_scope = self.0.iter().map(|point| point.scope).max().unwrap_or(1).max(1) as f32;
        let duration = (last.day_ms.0 - first.day_ms.0) as f32;
        let mut baseline = Vec::with_capacity(self.0.len());
        let mut completed = Vec::with_capacity(self.0.len());
        let mut started = Vec::with_capacity(self.0.len());
        let mut scope = Vec::with_capacity(self.0.len());
        for point in self.0 {
            let progress = if duration > 0.0 {
                (point.day_ms.0 - first.day_ms.0) as f32 / duration
            } else {
                1.0
            };
            let x = INSET + width * progress;
            let at = |count| Point::new(x, INSET + height * (1.0 - count as f32 / max_scope));
            baseline.push(at(0));
            completed.push(at(point.completed));
            started.push(at(point.completed + point.started));
            scope.push(at(point.scope));
        }
        let mut frame = Frame::new(renderer, bounds.size());
        let completed_color = Stage::Completed.color(theme);
        let started_color = Stage::Started.color(theme);
        let scope_color = theme.palette().text.scale_alpha(0.65);
        if self.0.len() > 1 {
            frame.fill(&band(&completed, &baseline), completed_color.scale_alpha(0.20));
            frame.fill(&band(&started, &completed), started_color.scale_alpha(0.20));
            draw_series(&mut frame, &baseline, theme.palette().text.scale_alpha(0.12));
        }
        draw_series(&mut frame, &scope, scope_color);
        if self.0.iter().any(|point| point.started > 0) {
            draw_series(&mut frame, &started, started_color);
        }
        if self.0.iter().any(|point| point.completed > 0) {
            draw_series(&mut frame, &completed, completed_color);
        }
        vec![frame.into_geometry()]
    }
}

fn band(top: &[Point], bottom: &[Point]) -> Path {
    Path::new(|path| {
        path.move_to(top[0]);
        for point in top.iter().skip(1).chain(bottom.iter().rev()) {
            path.line_to(*point);
        }
        path.close();
    })
}

fn draw_series(frame: &mut Frame, points: &[Point], color: Color) {
    if let [point] = points {
        frame.fill(&Path::circle(*point, 2.5), color);
        return;
    }
    let path = Path::new(|path| {
        path.move_to(points[0]);
        for point in &points[1..] {
            path.line_to(*point);
        }
    });
    frame.stroke(&path, Stroke::default().with_color(color).with_width(1.5));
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

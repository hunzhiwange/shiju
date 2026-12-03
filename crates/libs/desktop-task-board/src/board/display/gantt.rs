use super::super::{BoardView, task_status_marker, task_title, task_title_color};
use super::{DisplayView, scrollbar, strong};
use crate::message::TaskBoardMessage;
use crate::work_gantt::{TaskSpan, Timeline, task_span, timeline};
use crate::work_views::{GanttZoom, WorkDisplay};
use chrono::Utc;
use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_task_model::{StatusRole, Task, TaskWorkflow};
use desktop_ui_controls::overlays::PointBelowOverlay;
use desktop_ui_controls::right_click_area::RightClickArea;
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::{
    icon_svg, rounded_action_btn_style, settings_muted_text_style, settings_panel_style,
    settings_segment_button_style,
};
use iced::widget::{
    Space, button, column, container, responsive, row, scrollable, stack, svg, text, tooltip,
};
use iced::{Alignment, Border, Color, Element, Length, Point, Theme};

mod axis;

pub fn gantt_header_scroll_id(project_path: Option<&str>) -> iced::widget::Id {
    gantt_scroll_id("task-board-gantt-header", project_path)
}

pub fn gantt_body_scroll_id(project_path: Option<&str>) -> iced::widget::Id {
    gantt_scroll_id("task-board-gantt-body", project_path)
}

fn gantt_scroll_id(base: &'static str, project_path: Option<&str>) -> iced::widget::Id {
    project_path.map_or_else(|| base.into(), |path| format!("{base}/{path}").into())
}

const ROW_HEIGHT: f32 = 36.0;
const AXIS_HEIGHT: f32 = 58.0;
const LEFT_PORTION: u16 = 1;
const TIMELINE_PORTION: u16 = 3;
const SCROLL_GUTTER: u16 = 7;

pub(super) fn view<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    app: &BoardView<'a, M>,
    display: &DisplayView<'a>,
    tasks: &[&'a Task],
    workflow: Option<&TaskWorkflow>,
) -> Element<'a, M> {
    let i18n = I18n::new(app.desktop_locale);
    let scheduled = tasks
        .iter()
        .filter_map(|&task| task_span(task).map(|span| (task, span)))
        .collect::<Vec<_>>();
    let options = &display.options;
    let timeline = timeline(
        Utc::now().date_naive(),
        options.gantt_zoom,
        scheduled.iter().map(|(_, span)| *span),
    );
    let project_path = app.foreign_project_path;
    let toolbar = toolbar(options, i18n, timeline, !scheduled.is_empty(), project_path);
    if scheduled.is_empty() {
        return column![
            toolbar,
            container(text(i18n.__("无已排期任务")).size(13).style(settings_muted_text_style),)
                .center(Length::Fill)
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into();
    }

    let mut task_header =
        row![text(i18n.__("任务")).size(12).font(strong())].spacing(8).align_y(Alignment::Center);
    if display.show_project_heading && let Some(project_label) = &display.project_label {
        task_header = task_header.push(SingleLineLabel::new(project_label.clone(), 11.0));
    }
    let axis = Element::new(axis::PassiveHeader(
        scrollable(Element::new(axis::TimelineLayer::header(
            timeline,
            options.gantt_zoom,
            app.desktop_locale,
            project_path.map(str::to_owned),
        )))
        .id(gantt_header_scroll_id(project_path))
        .direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::new().width(0).scroller_width(0),
        ))
        .width(Length::FillPortion(TIMELINE_PORTION))
        .height(AXIS_HEIGHT),
    ));
    let header = container(
        row![
            container(task_header)
                .padding([0, 10])
                .align_y(Alignment::Center)
                .width(Length::FillPortion(LEFT_PORTION))
                .height(AXIS_HEIGHT)
                .style(|theme| label_cell_style(theme, false, true)),
            axis,
        ]
        .width(Length::Fill),
    )
    .padding([0, SCROLL_GUTTER]);
    let labels = column(scheduled.iter().map(|(task, span)| label_row(app, task, *span, i18n)))
        .width(Length::Fill);
    let tracks = column(scheduled.iter().map(|(task, span)| {
        let role = workflow.and_then(|workflow| workflow.status_role(task.status));
        track_row(app, task, *span, role, i18n, timeline)
    }))
    .width(timeline.width());
    let height = scheduled.len() as f32 * ROW_HEIGHT;
    let backgrounds =
        Element::new(axis::TimelineLayer::tracks(timeline, options.gantt_zoom, height));
    let track_content = stack([backgrounds, tracks.into()]).width(timeline.width()).height(height);
    let timeline_body = scrollable(track_content)
        .id(gantt_body_scroll_id(project_path))
        .direction(scrollable::Direction::Horizontal(scrollbar()))
        .width(Length::FillPortion(TIMELINE_PORTION))
        .on_scroll(move |viewport| {
            M::from(TaskBoardMessage::GanttHorizontalScrolled {
                x: viewport.absolute_offset().x,
                project_path: project_path.map(str::to_owned),
            })
        });
    let body = scrollable(
        container(
            row![container(labels).width(Length::FillPortion(LEFT_PORTION)), timeline_body,]
                .width(Length::Fill),
        )
        .padding([0, SCROLL_GUTTER]),
    )
    .direction(scrollable::Direction::Vertical(scrollbar()))
    .width(Length::Fill)
    .height(Length::Fill);
    let surface: Element<'a, M> =
        column![toolbar, header, body].width(Length::Fill).height(Length::Fill).into();

    let menu = app.task_board_context_menu.as_ref().and_then(|(id, x, y)| {
        scheduled
            .iter()
            .find(|(task, _)| !task.archived && &task.id == id)
            .map(|(task, _)| ((app.slots.context_menu)((**task).clone()), Point::new(*x, *y)))
    });
    let shown = menu.is_some();
    let (menu, anchor) = menu.unwrap_or_else(|| (Space::new().into(), Point::ORIGIN));
    PointBelowOverlay::new(surface, menu)
        .show(shown)
        .global_anchor(anchor)
        .within_window()
        .close_on_target_click(true)
        .gap(2.0)
        .on_close(M::from(TaskBoardMessage::ContextMenuClosed))
        .into()
}

fn toolbar<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    options: &WorkDisplay,
    i18n: I18n,
    timeline: Timeline,
    has_tasks: bool,
    project_path: Option<&'a str>,
) -> Element<'a, M> {
    let options = options.clone();
    container(responsive(move |size| {
        let zoom =
            row([(GanttZoom::Day, "按日"), (GanttZoom::Week, "按周"), (GanttZoom::Month, "按月")]
                .into_iter()
                .map(|(zoom, label)| {
                    let selected = options.gantt_zoom == zoom;
                    let next = WorkDisplay { gantt_zoom: zoom, ..options.clone() };
                    button(text(i18n.__(label)).size(12))
                        .padding([4, 7])
                        .style(move |theme, status| {
                            settings_segment_button_style(theme, status, selected)
                        })
                        .on_press(M::from(TaskBoardMessage::ChangeWorkDisplay(next)))
                        .into()
                }))
            .spacing(2);
        let show_completed = options.gantt_show_completed;
        let next = WorkDisplay { gantt_show_completed: !show_completed, ..options.clone() };
        let completed = button(text(i18n.__("显示已完成")).size(12))
            .padding([5, 8])
            .style(move |theme, status| {
                settings_segment_button_style(theme, status, show_completed)
            })
            .on_press(M::from(TaskBoardMessage::ChangeWorkDisplay(next)));
        let mut controls = row![zoom, Space::new().width(Length::Fill)]
            .spacing(6)
            .align_y(Alignment::Center)
            .height(Length::Fill);
        if has_tasks {
            let width = (size.width - 2.0 * f32::from(SCROLL_GUTTER)).max(0.0)
                * f32::from(TIMELINE_PORTION)
                / f32::from(LEFT_PORTION + TIMELINE_PORTION);
            let jump = button(text(i18n.__("跳到今天")).size(12))
                .padding([5, 8])
                .style(rounded_action_btn_style)
                .on_press(M::from(TaskBoardMessage::GanttSyncScroll {
                    x: timeline.centered_x(timeline.today_day, width),
                    project_path: project_path.map(str::to_owned),
                }));
            controls = controls.push(jump);
        }
        controls.push(completed).padding([0, 8]).into()
    }))
    .height(42)
    .width(Length::Fill)
    .into()
}

fn label_row<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    app: &BoardView<'a, M>,
    task: &'a Task,
    span: TaskSpan,
    i18n: I18n,
) -> Element<'a, M> {
    let title = task_title(task);
    let mut label = row![
        crate::task_type::marker(i18n, task.task_type),
        task_status_marker(task.status),
        container(
            text(task.id.as_str())
                .size(11)
                .wrapping(text::Wrapping::None)
                .style(settings_muted_text_style)
        )
        .width(62)
        .clip(true),
        SingleLineLabel::new(title, 13.0).color_maybe(task_title_color(task)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if span.inverted {
        label = label.push(tooltip(
            text("!").size(12).font(strong()).style(|theme: &Theme| text::Style {
                color: Some(theme.extended_palette().danger.base.color),
            }),
            container(text(i18n.__("开始日期晚于截止日期")).size(12))
                .padding(7)
                .style(settings_panel_style),
            tooltip::Position::Top,
        ));
    }
    let selected = app.task_board_selected_tasks.contains(&task.id);
    let label = container(label)
        .padding([0, 10])
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .height(ROW_HEIGHT)
        .clip(true)
        .style(move |theme| label_cell_style(theme, selected, false));
    context_target(
        app,
        task,
        button(label)
            .padding(0)
            .clip(true)
            .width(Length::Fill)
            .style(|theme, status| {
                let mut style = button::text(theme, status);
                if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                    style.background = Some(theme.palette().primary.scale_alpha(0.10).into());
                }
                style
            })
            .on_press(M::from(app.task_open_message(task)))
            .into(),
    )
}

fn label_cell_style(theme: &Theme, selected: bool, header: bool) -> container::Style {
    let palette = theme.extended_palette();
    let color = if selected {
        palette.primary.weak.color.scale_alpha(0.18)
    } else if header {
        palette.background.weak.color.scale_alpha(0.44)
    } else {
        Color::TRANSPARENT
    };
    container::Style {
        background: Some(color.into()),
        border: Border {
            color: palette.background.base.text.scale_alpha(0.09),
            width: 1.0,
            ..Border::default()
        },
        ..container::Style::default()
    }
}

fn track_row<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    app: &BoardView<'a, M>,
    task: &'a Task,
    span: TaskSpan,
    role: Option<StatusRole>,
    i18n: I18n,
    timeline: Timeline,
) -> Element<'a, M> {
    let Some(days) = timeline.clip_span(span) else {
        return Space::new().width(timeline.width()).height(ROW_HEIGHT).into();
    };
    let start = timeline.x_for_day(days.start);
    let (left, width) = if span.milestone {
        let width = 14.0;
        (
            (start + (timeline.day_width - width) / 2.0)
                .clamp(0.0, (timeline.width() - width).max(0.0)),
            width,
        )
    } else {
        (start, (days.end - days.start) as f32 * timeline.day_width)
    };
    let title = task_title(task);
    let mark: Element<'_, M> = if span.milestone {
        icon_svg(Icon::Diamond, 14.0)
            .style(move |theme: &Theme, _| svg::Style { color: Some(bar_color(theme, role)) })
            .into()
    } else if width >= 65.0 {
        SingleLineLabel::new(title.clone(), 11.0).color_maybe(task_title_color(task)).into()
    } else {
        Space::new().into()
    };
    let bar = button(container(mark).center_y(Length::Fill))
        .width(width)
        .height(if span.milestone { 18 } else { 22 })
        .clip(true)
        .padding(if span.milestone { [0, 0] } else { [0, 6] })
        .style(move |theme, status| {
            let palette = theme.extended_palette();
            let color = bar_color(theme, role);
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: (!span.milestone)
                    .then(|| color.scale_alpha(if hovered { 0.40 } else { 0.26 }).into()),
                text_color: palette.background.base.text,
                border: Border {
                    color: if span.inverted {
                        palette.danger.base.color
                    } else {
                        color.scale_alpha(0.70)
                    },
                    width: if span.inverted {
                        2.0
                    } else if span.milestone {
                        0.0
                    } else {
                        1.0
                    },
                    radius: 4.0.into(),
                },
                ..button::Style::default()
            }
        })
        .on_press(M::from(app.task_open_message(task)));
    let format_date = |date: Option<chrono::NaiveDate>| {
        date.map_or_else(|| "—".to_owned(), |value| value.to_string())
    };
    let mut help = column![
        text(title).size(12).font(strong()),
        text(format!("{} → {}", format_date(span.start_date), format_date(span.due_date)))
            .size(11)
            .style(settings_muted_text_style),
    ]
    .spacing(4);
    if span.inverted {
        help = help.push(text(i18n.__("开始日期晚于截止日期")).size(11).style(|theme: &Theme| {
            text::Style { color: Some(theme.extended_palette().danger.base.color) }
        }));
    }
    let mark = tooltip(
        context_target(app, task, bar.into()),
        container(help).padding(8).style(settings_panel_style),
        tooltip::Position::Top,
    )
    .gap(6)
    .snap_within_viewport(true);
    row![Space::new().width(left), mark]
        .width(timeline.width())
        .height(ROW_HEIGHT)
        .align_y(Alignment::Center)
        .into()
}

fn bar_color(theme: &Theme, role: Option<StatusRole>) -> Color {
    let palette = theme.extended_palette();
    match role {
        Some(StatusRole::Done) => palette.success.base.color,
        Some(StatusRole::Failed) => palette.danger.base.color,
        Some(
            StatusRole::Planning
            | StatusRole::Executing
            | StatusRole::Paused
            | StatusRole::ReviewReady
            | StatusRole::Review
            | StatusRole::Merging,
        ) => palette.warning.base.color,
        Some(StatusRole::Archived) => palette.background.base.text.scale_alpha(0.42),
        _ => palette.primary.base.color,
    }
}

fn context_target<'a, M: Clone + From<TaskBoardMessage> + 'a>(
    app: &BoardView<'a, M>,
    task: &Task,
    content: Element<'a, M>,
) -> Element<'a, M> {
    if task.archived || app.foreign_project_path.is_some() {
        return content;
    }
    let task_id = task.id.clone();
    Element::new(
        RightClickArea::new(
            content,
            Box::new(move |position| {
                M::from(TaskBoardMessage::ContextMenuOpened {
                    task_id: task_id.clone(),
                    x: position.x,
                    y: position.y,
                })
            }),
        )
        .use_global_position(),
    )
}

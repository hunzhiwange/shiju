//! Subagent roster and conversation header for the workspace side pane.

use std::cmp::Reverse;

use desktop_assets::assets::Icon;
use desktop_i18n::{
    I18n,
    chat::{elapsed, relative_time},
};
use desktop_ui_controls::agent_icons::subagent_badge;
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::status_animation::activity_spinner;
use desktop_ui_controls::system_settings_common::icons::icon_btn_svg_style;
use desktop_ui_controls::system_settings_common::{
    icon_btn, icon_svg, rounded_action_btn_style, settings_muted_text_style,
};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{Space, button, column, container, row, scrollable, text};
use iced::{Alignment, Border, Color, Element, Length, Theme};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Initializing,
    Queued,
    Running,
    Waiting,
    Completed,
    Failed,
    Interrupted,
    Cancelled,
    Unknown,
}

impl Status {
    pub fn is_active(self) -> bool {
        matches!(self, Self::Initializing | Self::Queued | Self::Running | Self::Waiting)
    }

    pub fn is_finished(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Interrupted | Self::Cancelled)
    }

    fn label(self) -> &'static str {
        match self {
            Self::Initializing => "正在初始化",
            Self::Queued => "排队中",
            Self::Running => "运行中",
            Self::Waiting => "等待中",
            Self::Completed => "已完成",
            Self::Failed => "失败",
            Self::Interrupted => "已中断",
            Self::Cancelled => "已取消",
            Self::Unknown => "待确认",
        }
    }

    fn color(self, theme: &Theme) -> Option<Color> {
        let palette = theme.extended_palette();
        match self {
            Self::Running => Some(palette.primary.strong.color),
            Self::Completed => Some(palette.success.strong.color),
            Self::Failed => Some(palette.danger.strong.color),
            _ => settings_muted_text_style(theme).color,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub session_id: String,
    pub agent: String,
    pub title: String,
    pub task: String,
    pub status: Status,
    pub elapsed: Option<u64>,
    pub finished_ms: Option<u64>,
    pub updated_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Open(String),
    Back,
}

pub(super) fn separator<Message: 'static>() -> Element<'static, Message> {
    container(Space::new())
        .height(1)
        .width(Length::Fill)
        .style(|theme: &Theme| container::Style {
            background: Some(
                theme.extended_palette().background.strong.color.scale_alpha(0.64).into(),
            ),
            ..Default::default()
        })
        .into()
}

pub(super) fn refresh_button<Message: Clone + 'static>(
    i18n: I18n,
    refresh: Option<Message>,
) -> Element<'static, Message> {
    icon_btn(Icon::ArrowRepeat, i18n.__("刷新"), refresh)
}

pub fn panel_header<Message: Clone + 'static>(
    i18n: I18n,
    title: &str,
    action: Option<Element<'static, Message>>,
    refresh: Option<Message>,
    close: Message,
) -> Element<'static, Message> {
    let title = container(
        row![
            icon_svg(Icon::Robot, 15.0).style(icon_btn_svg_style),
            SingleLineLabel::new(i18n.__(title).to_owned(), 14.0).shrink(),
            icon_btn(Icon::X, i18n.__("关闭"), Some(close)),
        ]
        .spacing(7)
        .align_y(Alignment::Center),
    )
    .padding([4, 8])
    .style(|theme: &Theme| container::Style {
        background: Some(theme.extended_palette().background.strong.color.scale_alpha(0.42).into()),
        border: Border { radius: 8.0.into(), ..Default::default() },
        ..Default::default()
    });
    let toolbar = container(
        row![title, Space::new().width(Length::Fill), action, refresh_button(i18n, refresh)]
            .spacing(7)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([7, 7]);

    column![toolbar, separator()].into()
}

pub fn summary<Message: Clone + 'static>(
    i18n: I18n,
    entries: Option<&[Entry]>,
    frame: usize,
    open: Message,
) -> Element<'static, Message> {
    let header = row![
        icon_svg(Icon::Robot, 15.0).style(icon_btn_svg_style),
        text(i18n.__("子智能体列表")).size(14).width(Length::Fill),
        icon_svg(Icon::ChevronRight, 12.0).style(icon_btn_svg_style),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let mut content = column![header].spacing(7).width(Length::Fill);
    if let Some(entries) = entries.filter(|entries| !entries.is_empty()) {
        let active = entries.iter().filter(|entry| entry.status.is_active()).count();
        let finished = entries.iter().filter(|entry| entry.status.is_finished()).count();
        let unconfirmed = entries.len() - active - finished;
        let active_count =
            i18n.format("进行中 %u 个", &[active.into()]).expect("valid active subagent count");
        let finished_count =
            i18n.format("已结束 %u 个", &[finished.into()]).expect("valid finished subagent count");
        let mut counts = row![
            active_label(active_count, active > 0, frame),
            text(finished_count).size(12).style(settings_muted_text_style),
        ];
        if unconfirmed > 0 {
            let count = i18n
                .format("待确认 %u 个", &[unconfirmed.into()])
                .expect("valid unconfirmed subagent count");
            counts = counts.push(text(count).size(12).style(settings_muted_text_style));
        }
        let counts = counts.spacing(9).width(Length::Fill).wrap().vertical_spacing(3);
        let mut badges = row![].spacing(4).align_y(Alignment::Center);
        let mut ordered = entries.iter().collect::<Vec<_>>();
        ordered.sort_by(|left, right| order(left).cmp(&order(right)));
        for entry in ordered.into_iter().take(3) {
            badges = badges.push(subagent_badge(&entry.session_id, &entry.agent, 20.0));
        }
        content = content.push(row![badges, counts].spacing(9).align_y(Alignment::Center));
    } else if entries.is_some() {
        content =
            content.push(text(i18n.__("暂无子智能体")).size(12).style(settings_muted_text_style));
    }

    button(content)
        .width(Length::Fill)
        .padding([10, 12])
        .style(rounded_action_btn_style)
        .on_press(open)
        .into()
}

fn active_label<Message: 'static>(
    label: String,
    active: bool,
    frame: usize,
) -> Element<'static, Message> {
    let label = text(label).size(12).style(settings_muted_text_style);
    if active {
        let spinner = activity_spinner(frame, 12.0).style(|theme: &Theme, _| {
            iced::widget::svg::Style { color: Some(theme.extended_palette().primary.strong.color) }
        });
        row![spinner, label].spacing(4).align_y(Alignment::Center).into()
    } else {
        label.into()
    }
}

pub fn roster<Message: Clone + 'static>(
    i18n: I18n,
    mut entries: Vec<Entry>,
    frame: usize,
    relative_bucket: impl Fn(u64) -> (u8, u64),
    stop_plan_run: impl Fn(&Entry) -> Option<Message>,
    emit: fn(Action) -> Message,
) -> Element<'static, Message> {
    if entries.is_empty() {
        return container(text(i18n.__("暂无子智能体")).size(13).style(settings_muted_text_style))
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into();
    }

    entries.sort_by(|left, right| order(left).cmp(&order(right)));
    let active_end = entries.partition_point(|entry| entry.status.is_active());
    let finished_start = entries.partition_point(|entry| !entry.status.is_finished());
    let mut content = column![].spacing(20).padding([12, 7]).width(Length::Fill);
    for (heading, group, active) in [
        ("进行中", &entries[..active_end], true),
        ("待确认", &entries[active_end..finished_start], false),
        ("已结束", &entries[finished_start..], false),
    ] {
        if group.is_empty() {
            continue;
        }
        let heading = container(active_label(
            format!("{} · {}", i18n.__(heading), group.len()),
            active,
            frame,
        ))
        .padding([0, 10]);
        let mut rows = column![heading].spacing(5).width(Length::Fill);
        for entry in group {
            let open = roster_row(i18n, entry, &relative_bucket, emit);
            let item = if let Some(stop) = stop_plan_run(entry) {
                row![open, stop_button(i18n, stop)].spacing(6).align_y(Alignment::Center).into()
            } else {
                open
            };
            rows = rows.push(item);
        }
        content = content.push(rows);
    }

    scrollable(content)
        .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4).spacing(7)))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn roster_row<Message: Clone + 'static>(
    i18n: I18n,
    entry: &Entry,
    relative_bucket: impl Fn(u64) -> (u8, u64),
    emit: fn(Action) -> Message,
) -> Element<'static, Message> {
    let (title, _) = identity(i18n, entry);
    let active = entry.status.is_active();
    let timing = if active {
        entry.elapsed.map(|seconds| elapsed(i18n, seconds))
    } else if entry.status.is_finished() {
        entry.finished_ms.map(|finished| relative_time(i18n, relative_bucket(finished)))
    } else {
        None
    };
    let show_status =
        timing.is_none() || !matches!(entry.status, Status::Running | Status::Completed);
    let mut metadata = column![].spacing(2).align_x(Alignment::End);
    if let Some(timing) = timing {
        metadata = metadata.push(text(timing).size(12).style(settings_muted_text_style));
    }
    if show_status {
        metadata = metadata.push(status_label(i18n, entry.status));
    }

    let mut labels =
        column![SingleLineLabel::new(title.to_owned(), 14.0)].spacing(3).width(Length::Fill);
    let task = entry.task.trim();
    if active && !task.is_empty() && task != title {
        labels = labels.push(muted_label(task.split_whitespace().collect::<Vec<_>>().join(" ")));
    }

    button(
        row![subagent_badge(&entry.session_id, &entry.agent, 28.0), labels, metadata]
            .spacing(9)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([8, 10])
    .clip(true)
    .style(move |theme: &Theme, status| {
        let mut style = rounded_action_btn_style(theme, status);
        style.border.width = 0.0;
        style.border.radius = 8.0.into();
        let palette = theme.extended_palette();
        style.background = match status {
            button::Status::Active if active => None,
            button::Status::Active => Some(if palette.is_dark {
                palette.background.base.color.scale_alpha(0.55).into()
            } else {
                palette.background.strong.color.scale_alpha(0.20).into()
            }),
            button::Status::Hovered => {
                Some(palette.background.strong.color.scale_alpha(0.48).into())
            }
            _ => style.background,
        };
        style
    })
    .on_press(emit(Action::Open(entry.session_id.clone())))
    .into()
}

fn order(entry: &Entry) -> (bool, bool, Reverse<u64>, &str) {
    (
        !entry.status.is_active(),
        entry.status.is_finished(),
        Reverse(entry.updated_ms),
        entry.session_id.as_str(),
    )
}

pub fn detail<'a, Message: Clone + 'static>(
    i18n: I18n,
    entry: Entry,
    model: Option<&str>,
    transcript: Element<'a, Message>,
    stop_plan_run: Option<Message>,
    emit: fn(Action) -> Message,
) -> Element<'a, Message> {
    let (title, agent) = identity(i18n, &entry);
    let mut labels =
        column![SingleLineLabel::new(title.to_owned(), 15.0)].spacing(3).width(Length::Fill);
    let details = [model.map(str::trim), Some(agent)]
        .into_iter()
        .flatten()
        .filter(|label| !label.is_empty() && *label != title)
        .collect::<Vec<_>>();
    if !details.is_empty() {
        labels = labels.push(muted_label(details.join(" · ")));
    }

    let mut metadata = column![status_label(i18n, entry.status)].spacing(3).align_x(Alignment::End);
    if let Some(seconds) = entry.elapsed {
        metadata =
            metadata.push(text(elapsed(i18n, seconds)).size(11).style(settings_muted_text_style));
    }
    let mut header = row![
        icon_btn(Icon::ArrowLeft, i18n.__("返回列表"), Some(emit(Action::Back))),
        subagent_badge(&entry.session_id, &entry.agent, 26.0),
        labels,
        metadata,
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if let Some(stop) = stop_plan_run {
        header = header.push(stop_button(i18n, stop));
    }
    let header = container(header).width(Length::Fill).padding([6, 7]);

    column![header, separator(), transcript].width(Length::Fill).height(Length::Fill).into()
}

fn stop_button<Message: Clone + 'static>(i18n: I18n, stop: Message) -> Element<'static, Message> {
    button(text(i18n.__("停止")).size(12))
        .padding([5, 8])
        .style(|theme, status| {
            let mut style = rounded_action_btn_style(theme, status);
            style.border.radius = 7.0.into();
            style
        })
        .on_press(stop)
        .into()
}

fn identity(i18n: I18n, entry: &Entry) -> (&str, &str) {
    let agent = i18n.__(entry.agent.trim());
    let title = entry.title.trim();
    let title = if title.is_empty() {
        if agent.is_empty() { i18n.__("子智能体") } else { agent }
    } else {
        title
    };
    (title, agent)
}

fn muted_label<'a, Message: 'a>(label: String) -> Element<'a, Message> {
    container(SingleLineLabel::new(label, 12.0))
        .width(Length::Fill)
        .style(|theme| container::Style {
            text_color: settings_muted_text_style(theme).color,
            ..Default::default()
        })
        .into()
}

fn status_label(i18n: I18n, status: Status) -> text::Text<'static> {
    text(i18n.__(status.label()))
        .size(11)
        .style(move |theme| text::Style { color: status.color(theme) })
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "subagents_tests.rs"]
mod tests;

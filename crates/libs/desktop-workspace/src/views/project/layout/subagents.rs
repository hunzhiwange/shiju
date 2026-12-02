//! Read-only subagent roster and conversation header for the workspace side pane.

use std::cmp::Reverse;

use desktop_assets::assets::Icon;
use desktop_i18n::{I18n, chat::elapsed};
use desktop_ui_controls::agent_icons::subagent_badge;
use desktop_ui_controls::system_settings_common::icons::icon_btn_svg_style;
use desktop_ui_controls::system_settings_common::{
    icon_svg, rounded_action_btn_style, settings_muted_text_style,
};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{button, column, container, row, scrollable, text};
use iced::{Alignment, Color, Element, Length, Theme};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Queued,
    Running,
    Waiting,
    Completed,
    Failed,
    Cancelled,
    Unknown,
}

impl Status {
    pub fn is_active(self) -> bool {
        matches!(self, Self::Queued | Self::Running | Self::Waiting)
    }

    fn label(self) -> &'static str {
        match self {
            Self::Queued => "排队中",
            Self::Running => "运行中",
            Self::Waiting => "等待中",
            Self::Completed => "已完成",
            Self::Failed => "失败",
            Self::Cancelled => "已取消",
            Self::Unknown => "状态未知",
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
    pub updated_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Open(String),
    Back,
}

pub fn summary<Message: Clone + 'static>(
    i18n: I18n,
    entries: Option<&[Entry]>,
    open: Message,
) -> Element<'static, Message> {
    let header = row![
        text(i18n.__("子智能体列表")).size(14).width(Length::Fill),
        icon_svg(Icon::ChevronRight, 12.0).style(icon_btn_svg_style),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let mut content = column![header].spacing(7).width(Length::Fill);
    if let Some(entries) = entries.filter(|entries| !entries.is_empty()) {
        let active = entries.iter().filter(|entry| entry.status.is_active()).count();
        let finished = entries.len() - active;
        let active_count =
            i18n.format("进行中 %u 个", &[active.into()]).expect("valid active subagent count");
        let finished_count =
            i18n.format("已结束 %u 个", &[finished.into()]).expect("valid finished subagent count");
        let counts = row![
            text(active_count).size(12).style(settings_muted_text_style),
            text(finished_count).size(12).style(settings_muted_text_style),
        ]
        .spacing(9)
        .width(Length::Fill)
        .wrap()
        .vertical_spacing(3);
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

pub fn roster<Message: Clone + 'static>(
    i18n: I18n,
    mut entries: Vec<Entry>,
    emit: fn(Action) -> Message,
) -> Element<'static, Message> {
    if entries.is_empty() {
        return container(text(i18n.__("暂无子智能体")).size(13).style(settings_muted_text_style))
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into();
    }

    entries.sort_by(|left, right| order(left).cmp(&order(right)));
    let finished_at = entries.partition_point(|entry| entry.status.is_active());
    let mut content = column![].spacing(16).width(Length::Fill);
    for (heading, group) in
        [("进行中", &entries[..finished_at]), ("已结束", &entries[finished_at..])]
    {
        if group.is_empty() {
            continue;
        }
        let mut rows = column![text(i18n.__(heading)).size(12).style(settings_muted_text_style)]
            .spacing(6)
            .width(Length::Fill);
        for entry in group {
            rows = rows.push(
                button(
                    row![
                        identity(i18n, entry),
                        icon_svg(Icon::ChevronRight, 12.0).style(icon_btn_svg_style),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([8, 10])
                .style(rounded_action_btn_style)
                .on_press(emit(Action::Open(entry.session_id.clone()))),
            );
        }
        content = content.push(rows);
    }

    scrollable(content)
        .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4).spacing(7)))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn order(entry: &Entry) -> (bool, Reverse<u64>, &str) {
    (!entry.status.is_active(), Reverse(entry.updated_ms), entry.session_id.as_str())
}

pub fn detail<'a, Message: Clone + 'static>(
    i18n: I18n,
    entry: Entry,
    transcript: Element<'a, Message>,
    emit: fn(Action) -> Message,
) -> Element<'a, Message> {
    let back = button(
        row![
            icon_svg(Icon::ArrowLeft, 12.0).style(icon_btn_svg_style),
            text(i18n.__("返回列表")).size(12),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([5, 8])
    .style(rounded_action_btn_style)
    .on_press(emit(Action::Back));

    column![back, identity(i18n, &entry), transcript]
        .spacing(10)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn identity<'a, Message: 'a>(i18n: I18n, entry: &Entry) -> Element<'a, Message> {
    let agent = i18n.__(entry.agent.trim());
    let title = entry.title.trim();
    let title = if title.is_empty() {
        if agent.is_empty() { i18n.__("子智能体") } else { agent }
    } else {
        title
    };
    let status = entry.status;
    let mut metadata = row![].spacing(9).align_y(Alignment::Center);
    if !agent.is_empty() && agent != title {
        metadata = metadata.push(
            text(display_format::truncate(agent, 36)).size(11).style(settings_muted_text_style),
        );
    }
    metadata = metadata.push(
        text(i18n.__(status.label()))
            .size(11)
            .style(move |theme| text::Style { color: status.color(theme) }),
    );
    if let Some(seconds) = entry.elapsed {
        metadata =
            metadata.push(text(elapsed(i18n, seconds)).size(11).style(settings_muted_text_style));
    }

    let mut content = column![
        text(display_format::truncate(title, 96)).size(14).wrapping(text::Wrapping::WordOrGlyph),
        metadata.wrap().vertical_spacing(3),
    ]
    .width(Length::Fill)
    .spacing(4);
    let task = entry.task.trim();
    if !task.is_empty() && task != title {
        let summary = task.split_whitespace().collect::<Vec<_>>().join(" ");
        content = content.push(
            text(display_format::truncate(&summary, 140))
                .size(12)
                .wrapping(text::Wrapping::WordOrGlyph)
                .style(settings_muted_text_style),
        );
    }

    row![subagent_badge(&entry.session_id, &entry.agent, 26.0), content]
        .spacing(9)
        .width(Length::Fill)
        .into()
}

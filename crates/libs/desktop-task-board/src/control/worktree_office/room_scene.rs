use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_task_executor::executor::state::{WorktreeSlotSnapshot, WorktreeState};
use desktop_task_model::Task;
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::icons::icon_btn_svg_style;
use desktop_ui_controls::system_settings_common::{
    icon_svg, rounded_action_btn_style, settings_muted_text_style,
};
use iced::widget::{button, column, container, row, svg, text};
use iced::{Alignment, Border, Element, Length, Theme};

use crate::control::ControlView;
use crate::message::TaskBoardMessage as Message;

use super::super::helpers::{
    employee_activity, format_duration_ms, slot_task, worktree_log_preview_lines,
    worktree_state_hint, worktree_state_label,
};
use super::{HEADING_FONT, Tone, feature_style, panel_style, status_dot, task_tone, worktree_tone};

pub(super) fn build_worktree_card<'a>(
    app: &ControlView<'a>,
    slot: &'a WorktreeSlotSnapshot,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.desktop_locale);
    let tone = worktree_tone(slot.state);
    let activity = employee_activity(app, slot);
    let seat = i18n.format("工位 %s", &[slot.id.as_str().into()]).expect("valid seat template");
    let (name, identity) = match activity.key.as_deref() {
        Some(key) => {
            let name = if key == desktop_task_model::TASK_AGENT_MAIN {
                i18n.__("主智能体")
            } else if activity.label.trim().is_empty() {
                key
            } else {
                activity.label.as_str()
            };
            let availability = i18n.__(if activity.available { "可用" } else { "不可用" });
            let identity = if name == key {
                format!("{seat} · {availability}")
            } else {
                format!("{seat} · {key} · {availability}")
            };
            (name.to_owned(), identity)
        }
        None => (seat, i18n.__("未分配智能体").to_owned()),
    };

    let glyph = if activity.key.is_some() { Icon::Robot } else { Icon::HddNetwork };
    let portrait = container(tinted_icon(glyph, 23.0, tone))
        .center(44)
        .style(move |theme| icon_tile_style(theme, tone));
    let header = row![
        portrait,
        column![SingleLineLabel::new(name, 15.0).font(HEADING_FONT), muted_line(identity, 12.0),]
            .spacing(3)
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let status = status_badge(i18n.__(worktree_state_label(slot.state)), tone);
    let needs_attention = matches!(slot.state, WorktreeState::Tainted | WorktreeState::Dead);
    let recycle_icon = if needs_attention {
        tinted_icon(Icon::ArrowRepeat, 13.0, Tone::Red)
    } else {
        icon_svg(Icon::ArrowRepeat, 13.0).style(icon_btn_svg_style)
    };
    let recycle = button(
        row![recycle_icon, text(i18n.__("回收")).size(12)]
            .spacing(5)
            .align_y(Alignment::Center),
    )
    .padding([6, 9])
    .style(move |theme, status| {
        let mut style = rounded_action_btn_style(theme, status);
        style.border.radius = 7.0.into();
        if needs_attention {
            style.text_color = Tone::Red.color(theme);
        }
        style
    })
    .on_press(Message::RecycleWorktreeSlotPressed { slot_id: slot.id.clone() });

    container(
        column![
            header,
            build_worktree_activity(app, slot),
            row![container(status).width(Length::Fill), recycle]
                .spacing(8)
                .align_y(Alignment::Center),
        ]
        .spacing(10),
    )
    .padding(12)
    .width(Length::FillPortion(1))
    .style(move |theme| {
        let mut style = panel_style(theme);
        if slot.state == WorktreeState::Busy {
            style.border.color = tone.color(theme).scale_alpha(0.46);
        }
        style
    })
    .into()
}

fn build_worktree_activity<'a>(
    app: &ControlView<'a>,
    slot: &'a WorktreeSlotSnapshot,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.desktop_locale);
    let tone = worktree_tone(slot.state);
    let now_ms = runtime_time::now_ms();
    let task = slot_task(app, slot);
    let hint = i18n.__(worktree_state_hint(slot.state));
    let detail: Element<'a, Message> = if let Some(task) = task {
        task_details(i18n, task, now_ms)
    } else if let Some(id) = slot.leased_task_id.as_deref() {
        let title = i18n.format("任务 %s", &[id.into()]).expect("valid task template");
        column![SingleLineLabel::new(title, 13.0).font(HEADING_FONT), muted_line(hint.into(), 12.0)]
            .spacing(4)
            .into()
    } else {
        text(hint)
            .size(12)
            .wrapping(text::Wrapping::WordOrGlyph)
            .style(settings_muted_text_style)
            .into()
    };

    let activity = container(
        row![tinted_icon(Icon::Terminal, 16.0, tone), container(detail).width(Length::Fill),]
            .spacing(9)
            .align_y(Alignment::Center),
    )
    .padding([10, 11])
    .width(Length::Fill)
    .style(move |theme| {
        let mut style = feature_style(theme, tone);
        style.border.radius = 8.0.into();
        style
    });
    let reason = slot
        .taint_reason
        .as_deref()
        .filter(|reason| slot.state == WorktreeState::Tainted && !reason.is_empty())
        .map(|reason| {
            text(reason)
                .size(12)
                .wrapping(text::Wrapping::WordOrGlyph)
                .style(settings_muted_text_style)
        });
    let logs = (slot.state == WorktreeState::Busy).then(|| log_preview(app, slot, now_ms));
    column![activity, reason, logs].spacing(8).width(Length::Fill).into()
}

fn task_details<'a>(i18n: I18n, task: &Task, now_ms: u64) -> Element<'a, Message> {
    let title = crate::board::numbered_title(&task.id, &crate::board::task_title(task));
    let status = status_badge(
        desktop_task_model::i18n::status_label(i18n, task.status),
        task_tone(task.status),
    );
    let duration = task.display_execution_duration_ms(now_ms).map(|duration| {
        text(format_duration_ms(duration)).size(11).style(settings_muted_text_style)
    });
    column![
        SingleLineLabel::new(title, 13.0).font(HEADING_FONT),
        row![status, duration].spacing(7).align_y(Alignment::Center).wrap(),
    ]
    .spacing(5)
    .into()
}

fn log_preview<'a>(
    app: &ControlView<'a>,
    slot: &WorktreeSlotSnapshot,
    now_ms: u64,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.desktop_locale);
    let header = row![
        tinted_icon(Icon::Journals, 13.0, Tone::Muted),
        text(i18n.__("日志")).size(11).style(settings_muted_text_style),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let lines = worktree_log_preview_lines(app, slot, now_ms)
        .into_iter()
        .fold(column![].spacing(3), |lines, line| lines.push(muted_line(line, 11.0)));
    container(column![header, lines].spacing(5))
        .padding([8, 10])
        .width(Length::Fill)
        .style(|theme| {
            container::Style::default()
                .background(theme.palette().background)
                .border(iced::border::rounded(8))
        })
        .into()
}

pub(super) fn status_badge<'a>(label: impl text::IntoFragment<'a>, tone: Tone) -> Element<'a, Message> {
    container(row![status_dot(tone), text(label).size(11)].spacing(5).align_y(Alignment::Center))
        .padding([3, 7])
        .style(move |theme| {
            let color = tone.color(theme);
            container::Style {
                background: Some(color.scale_alpha(0.10).into()),
                text_color: Some(color),
                border: iced::border::rounded(6),
                ..Default::default()
            }
        })
        .into()
}

fn tinted_icon(icon: Icon, size: f32, tone: Tone) -> svg::Svg<'static> {
    icon_svg(icon, size).style(move |theme, _| svg::Style { color: Some(tone.color(theme)) })
}

fn icon_tile_style(theme: &Theme, tone: Tone) -> container::Style {
    let accent = tone.color(theme);
    container::Style::default().background(accent.scale_alpha(0.12)).border(Border {
        color: accent.scale_alpha(0.20),
        width: 1.0,
        radius: 9.0.into(),
    })
}

pub(super) fn muted_line<'a>(value: String, size: f32) -> Element<'a, Message> {
    container(SingleLineLabel::new(value, size))
        .width(Length::Fill)
        .style(|theme: &Theme| container::Style {
            text_color: settings_muted_text_style(theme).color,
            ..Default::default()
        })
        .into()
}

#[cfg(test)]
#[path = "room_scene_tests.rs"]
mod room_scene_tests;

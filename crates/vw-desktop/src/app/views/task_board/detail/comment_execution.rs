use super::{
    AVATAR_GAP, COMMENT_AVATAR_SIZE, TextBlock, event, icon, icon_button, icon_svg, muted,
    quiet_action,
};
use crate::app::Message;
use crate::app::i18n::I18n;
use desktop_assets::assets::Icon;
use desktop_task_board::detail::{Event, State};
use desktop_ui_controls::agent_icons;
use desktop_ui_controls::icons::acp_agent_icon;
use desktop_ui_controls::system_settings_common::settings_icon_tile_style;
use iced::widget::{button, column, container, row, svg};
use iced::{Alignment, Element, Font, Length};
use vw_api_agent_scheduler::{
    AgentSchedulerTaskAgentTurnDto as Turn, AgentSchedulerTaskAgentTurnStatus as Status,
    TASK_REPLY_PROFILE_PREFIX,
};

pub(super) fn agent_label(i18n: I18n, agent: &str) -> String {
    match agent.strip_prefix(TASK_REPLY_PROFILE_PREFIX) {
        Some("main") => i18n.__("默认智能体").to_owned(),
        Some(profile) => profile.to_owned(),
        None => desktop_task_board::draft::task_acp_agent_label(Some(agent)),
    }
}

pub(super) fn agent_icon(agent: &str, size: f32) -> Element<'static, Message> {
    match agent.strip_prefix(TASK_REPLY_PROFILE_PREFIX) {
        Some(profile) => agent_icons::glyph(agent_icons::native_default(profile), size),
        None => acp_agent_icon(agent, size),
    }
}

pub(super) fn view<'a>(
    i18n: I18n,
    state: &State,
    comment_id: &str,
    turn: &'a Turn,
    selection: &TextBlock,
) -> Element<'a, Message> {
    let (mark, label) = match turn.status {
        Status::Queued => (Icon::Clock, "等待 ACP 会话"),
        Status::Running => (Icon::ArrowClockwise, "运行中"),
        Status::Completed => (Icon::CheckCircle, "已完成"),
        Status::Stopped => (Icon::Square, "已停止"),
        Status::Failed => (Icon::X, "ACP 回复失败"),
    };
    let status_mark = if turn.status == Status::Completed {
        icon_svg(mark, 14.0).style(|theme, _| svg::Style {
            color: Some(theme.extended_palette().success.base.color),
        })
    } else {
        icon(mark)
    };
    let agent = desktop_task_board::draft::task_acp_agent_label(Some(&turn.agent));
    let selected = selection.row();
    let metadata = row![
        selected.heading(agent, 13.0, Length::Shrink),
        status_mark,
        selected.muted(i18n.__(label), 12.0, Length::Shrink),
    ]
        .spacing(6)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .wrap();
    let avatar = container(acp_agent_icon(&turn.agent, 16.0))
        .center_x(f32::from(COMMENT_AVATAR_SIZE))
        .center_y(f32::from(COMMENT_AVATAR_SIZE))
        .style(settings_icon_tile_style);
    let mut tools = row![].spacing(7).align_y(Alignment::Center);
    let mut tools_width = Length::Shrink;
    let mut body = column![].spacing(8).width(Length::Fill);
    if let Some(execution) = &turn.execution {
        let expanded = state.expanded_reply_executions.contains(comment_id);
        let count = execution.steps.len();
        if count != 0 {
            let step_count = if count == 1 {
                i18n.__("1 个步骤").to_owned()
            } else {
                i18n.format("%u 个步骤", &[count.into()]).expect("valid execution step count")
            };
            let toggle = button(
                row![
                    muted(i18n.__(if expanded {
                        "收起执行过程"
                    } else {
                        "查看执行过程"
                    })),
                    icon(if expanded { Icon::ChevronUp } else { Icon::ChevronDown }),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .padding([4, 6])
            .style(quiet_action)
            .on_press(event(Event::ToggleReplyExecution(comment_id.to_owned())));
            tools_width = Length::FillPortion(2);
            tools = tools.push(toggle).push(selected.muted(step_count, 12.0, Length::Shrink));
            if expanded {
                body = body.push(
                    column(execution.steps.iter().map(|step| {
                        let title = i18n
                            .format("步骤 %u", &[(u64::from(step.index) + 1).into()])
                            .expect("valid execution step number");
                        let selected = selection.row();
                        row![
                            icon(if step.completed { Icon::Check } else { Icon::Clock }),
                            selected.muted(title, 12.0, Length::Fill),
                            selected.muted(
                                i18n.__(if step.completed {
                                    "已完成"
                                } else {
                                    "步骤未完成"
                                }),
                                12.0,
                                Length::Shrink
                            ),
                        ]
                        .extend(
                            step.duration_ms
                                .map(|ms| selected.muted(duration(i18n, ms), 12.0, Length::Shrink)),
                        )
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .into()
                    }))
                    .padding([6, 8])
                    .spacing(6),
                );
            }
        }
        tools =
            tools.push(selected.muted(duration(i18n, execution.duration_ms), 12.0, Length::Shrink));
    }
    if state.data.as_ref().and_then(|detail| detail.reply_active_turn_id.as_deref())
        == Some(comment_id)
    {
        tools = tools.push(icon_button(
            Icon::Square,
            i18n.__("停止 ACP 回复"),
            (!state.write_pending()).then(|| event(Event::StopReply(comment_id.to_owned()))),
        ));
    }
    if !turn.response.is_empty() {
        body = body.push(selection.row().formatted(
            turn.response.as_str(),
            14.0,
            Length::Fill,
            Font::DEFAULT,
            1.5.into(),
        ));
    }
    let tools =
        container(tools.wrap().align_x(Alignment::End)).align_x(Alignment::End).width(tools_width);
    let header = row![metadata, tools].spacing(7).align_y(Alignment::Center);
    row![avatar, column![header, body].spacing(6)].spacing(AVATAR_GAP).width(Length::Fill).into()
}

fn duration(i18n: I18n, ms: u64) -> String {
    if ms < 1000 {
        i18n.format("%u 毫秒", &[ms.into()]).expect("valid execution duration")
    } else {
        display_format::format_duration((ms / 1000) as i64)
    }
}

use super::super::execution_sessions::{
    RunStatus, RunSummary, display_model, format_duration, run_agent_icon, run_agent_title,
};
use super::{COMMENT_AVATAR_SIZE, event};
use crate::app::i18n::I18n;
use crate::app::{App, Message};
use desktop_task_board::detail::Event;
use desktop_ui_controls::agent_icons;
use desktop_ui_controls::icons::acp_agent_icon;
use desktop_ui_controls::system_settings_common::settings_icon_tile_style;
use iced::Element;
use iced::widget::container;
use vw_api_agent_scheduler::{
    AgentSchedulerTaskAgentTurnDto as Turn, AgentSchedulerTaskAgentTurnStatus as Status,
    TASK_REPLY_PROFILE_PREFIX,
};
use vw_api_chat_identity::SessionAgentIdentity;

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

pub(super) fn agent_avatar(
    app: &App,
    agent: &str,
    binding: Option<&SessionAgentIdentity>,
) -> Element<'static, Message> {
    let icon = binding
        .and_then(|binding| run_agent_icon(app, binding, 16.0))
        .unwrap_or_else(|| agent_icon(agent, 16.0));
    container(icon)
        .center_x(f32::from(COMMENT_AVATAR_SIZE))
        .center_y(f32::from(COMMENT_AVATAR_SIZE))
        .style(settings_icon_tile_style)
        .into()
}

pub(super) fn reply_agent_title(
    i18n: I18n,
    agent: &str,
    binding: Option<&SessionAgentIdentity>,
) -> String {
    binding.map_or_else(|| agent_label(i18n, agent), |binding| run_agent_title(i18n, binding))
}

pub(in crate::app::views::task_board::detail) fn view(
    app: &App,
    i18n: I18n,
    comment_id: &str,
    turn: &Turn,
    bordered: bool,
) -> Element<'static, Message> {
    let status = match turn.status {
        Status::Queued => RunStatus::Queued,
        Status::Running => RunStatus::Running,
        Status::Completed => RunStatus::Completed,
        Status::Stopped => RunStatus::Stopped,
        Status::Failed => RunStatus::Failed,
    };
    let duration =
        turn.execution.as_ref().map(|execution| format_duration(i18n, execution.duration_ms));
    let detail = turn
        .execution
        .as_ref()
        .map(|execution| execution.steps.len())
        .filter(|&count| count > 0)
        .map(|count| {
            if count == 1 {
                i18n.__("1 个步骤").to_owned()
            } else {
                i18n.format("%u 个步骤", &[count.into()]).expect("valid execution step count")
            }
        });
    let avatar = match &turn.agent_binding {
        Some(binding) => run_agent_icon(app, binding, 20.0),
        None => Some(agent_icon(&turn.agent, 20.0)),
    };
    let model =
        display_model(turn.execution.as_ref().and_then(|execution| execution.model.as_deref()));
    RunSummary {
        title: reply_agent_title(i18n, &turn.agent, turn.agent_binding.as_ref()),
        model: model.map(str::to_owned),
        status,
        duration,
        detail,
        avatar,
    }
    .view(
        i18n,
        app.status_animation_frame,
        Some(event(Event::OpenReplyExecution(comment_id.to_owned()))),
        bordered,
    )
}

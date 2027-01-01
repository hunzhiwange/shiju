use crate::app::{App, Message, message};
use iced::Element;
use vw_api_chat_identity::ReasoningEffortDto;
use desktop_chat_input::input_panel::{send_controls as controls, send_message::Message as Event};
pub(super) fn map(event: Event) -> Message {
    match event {
        Event::SelectChatSendBehavior(value) => Message::View(Box::new(message::ViewMessage::SelectChatSendBehavior(value))),
        Event::ToggleSendModePopover => Message::View(Box::new(message::ViewMessage::ToggleSendModePopover)),
        Event::CloseSendModePopover => Message::View(Box::new(message::ViewMessage::CloseSendModePopover)),
        Event::ToggleFullAccessPermission => Message::Chat(Box::new(message::ChatMessage::ToggleFullAccessPermission)),
        Event::WorkflowModeToggled(value) => Message::Chat(Box::new(message::ChatMessage::WorkflowModeToggled(value))),
        Event::SendPressed => Message::Chat(Box::new(message::ChatMessage::SendPressed)),
        Event::CancelPressed => Message::Chat(Box::new(message::ChatMessage::CancelPressed)),
        #[cfg(not(target_arch = "wasm32"))]
        Event::VoiceChatStart => Message::Voice(Box::new(crate::app::message::voice::Event::ChatStart)),
        Event::AddTaskFromInput(value) => Message::TaskBoard(Box::new(message::TaskBoardMessage::AddTaskFromInput(value))),
        Event::AddTaskFromInputWithOptions { content, priority, model, reasoning_effort } => Message::TaskBoard(Box::new(message::TaskBoardMessage::AddTaskFromInputWithOptions { content, priority, model, reasoning_effort })),
    }
}
pub(super) fn has_permission_context(app: &App) -> bool {
    let directory = app.session_state.active_session_id.as_deref().and_then(|id| app.known_session_directory(id));
    controls::has_permission_context(directory.as_deref(), app.navigation_tabs.project_path.as_deref())
}

pub fn send_button<'a>(
    app: &'a App,
    runtime: &crate::app::state::SessionRuntimeState,
    show_send_mode: bool,
    enabled: bool,
    can_send: bool,
    is_requesting: bool,
) -> Element<'a, Message> {
    #[cfg(not(target_arch = "wasm32"))]
    let voice_available = controls::voice_available(&app.voice) && {
        controls::voice_session_available(runtime.task_mode_enabled, runtime.workflow_mode_enabled, runtime.acp_agent.is_some())
    };
    #[cfg(target_arch = "wasm32")]
    let voice_available = false;
    let blocked = runtime.native_blocked();
    let (enabled, can_send) = (enabled && !blocked, can_send && !blocked);
    use crate::app::components::top_bar::{ChatLayout, chat_layout};
    let layout = chat_layout(app);
    if matches!(layout, ChatLayout::Qq2009 | ChatLayout::Wechat) && enabled && !is_requesting {
        use desktop_ui_controls::system_settings_common::styles::primary_action_btn_style;
        use iced::widget::{button, text};
        let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
        return button(text(i18n.__("发送")).size(13))
            .padding([5, 18])
            .style(move |theme, status| {
                if layout == ChatLayout::Wechat {
                    return controls::prominent_action_style(theme, status, can_send);
                }
                let mut style = primary_action_btn_style(theme, status);
                style.border.radius = 3.0.into();
                style
            })
            .on_press_maybe(can_send.then(|| map(Event::SendPressed)))
            .into();
    }
    controls::send_button(crate::app::i18n::I18n::new(app.general_settings.desktop_locale), app.session_state.chat_send_behavior, show_send_mode, voice_available, enabled, can_send, is_requesting).map(map)
}
pub fn pool_button(
    i18n: crate::app::i18n::I18n,
    enabled: bool,
    task_mode_enabled: bool,
    input_text: String,
    task_mode_priority: String,
    task_mode_model: String,
    task_mode_reasoning_effort: Option<ReasoningEffortDto>,
) -> Element<'static, Message> { controls::pool_button(i18n, enabled, task_mode_enabled, input_text, task_mode_priority, task_mode_model, task_mode_reasoning_effort).map(map) }
pub fn workflow_mode_button(
    i18n: crate::app::i18n::I18n,
    active: bool,
) -> Element<'static, Message> { controls::workflow_mode_button(i18n, active).map(map) }
pub fn cancel_button(i18n: crate::app::i18n::I18n, submit_anim: u8) -> Element<'static, Message> { controls::cancel_button(i18n, submit_anim).map(map) }

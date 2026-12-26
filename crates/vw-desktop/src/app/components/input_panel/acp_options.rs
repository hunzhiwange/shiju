use crate::app::{App, Message, i18n::I18n, message::ChatMessage};
use iced::Element;
use desktop_chat_input::input_panel::acp_options as shared;
fn emit(action: shared::Action) -> Message {
    Message::Chat(match action {
        shared::Action::AcpOptionsOpen => ChatMessage::AcpOptionsOpen,
        shared::Action::AcpOptionsClose => ChatMessage::AcpOptionsClose,
        shared::Action::AcpOptionSelected(selection) => ChatMessage::AcpOptionSelected(selection),
        shared::Action::AcpModelSourceSelected(source) => ChatMessage::AcpModelSourceSelected(source),
    })
}
pub(super) fn state<'a>(app: &App, runtime: &'a crate::app::state::SessionRuntimeState) -> shared::OptionsState<'a> {
    shared::OptionsState {
        i18n: I18n::new(app.general_settings.desktop_locale), acp_agent: runtime.acp_agent.as_deref(),
        acp_options: &runtime.acp_options_state.options, acp_model_source: runtime.acp_model_source,
        is_requesting: runtime.request_lifecycle.is_requesting
            || runtime.request_lifecycle.active_agent_request.is_some()
            || !runtime.request_lifecycle.queue.is_empty(),
        acp_options_pending: runtime.acp_options_state.pending || runtime.acp_options_state.native.native_pending() || runtime.full_access_saving,
        source_pending: runtime.acp_options_state.source_pending.is_some(),
        full_access_enabled: runtime.full_access_enabled,
    }
}
pub(super) fn entry<'a>(app: &'a App, runtime: Option<&crate::app::state::SessionRuntimeState>) -> Option<Element<'a, Message>> {
    let runtime = runtime.filter(|runtime| runtime.acp_agent.is_some() && !runtime.is_employee_chat())?;
    shared::entry(I18n::new(app.general_settings.desktop_locale), true,
        !runtime.request_lifecycle.is_requesting && !runtime.full_access_saving
            && !runtime.acp_options_state.pending && !runtime.acp_options_state.native.native_pending() && runtime.acp_options_state.source_pending.is_none(), emit)
}
pub(super) fn reasoning_control(app: &App, runtime: &crate::app::state::SessionRuntimeState) -> Option<Element<'static, Message>> {
    if runtime.acp_model_source == vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal {
        return None;
    }
    app.session_state.active_session_id.as_ref()?;
    shared::reasoning_effort_control(&state(app, runtime), emit)
}
pub(super) fn source_switch<'a>(app: &'a App, runtime: &crate::app::state::SessionRuntimeState) -> Element<'a, Message> {
    shared::source_switch(&state(app, runtime), app.current_session_has_started(), emit)
}
fn source_controls_for<'a>(app: &'a App, runtime: &crate::app::state::SessionRuntimeState) -> Element<'a, Message> {
    let input = state(app, runtime);
    if app.forced_draft_model().is_some() {
        return iced::widget::text(input.i18n.__("当前模型由智能体配置固定")).size(13).into();
    }
    let source = shared::source_controls(
        &input,
        app.current_session_has_started(),
        |title, description| {
            let title = input.i18n.__(title);
            crate::app::components::system_settings_common::settings_hover_help_label(
                input.i18n,
                &app.appearance.app_theme,
                title,
                crate::app::components::system_settings_common::settings_field_label(title),
                description,
            )
            .wrap()
            .into()
        },
        emit,
    );
    if runtime.acp_model_source == vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal {
        let picker = super::model_popover::native_picker(runtime);
        let controls = picker.native_controls(input.i18n, "chat-options",
            desktop_chat_input::input_panel::model_views::can_edit_native(&input))
            .map(super::model_popover::emit_native);
        return iced::widget::column![source, controls].spacing(10).into();
    }
    source
}
pub(crate) fn with_modal<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    let Some(runtime) = app.current_session_runtime_ref().filter(|r| r.acp_options_state.open && r.acp_agent.is_some()) else { return base; };
    let input = state(app, runtime);
    let can_change = super::send_controls::has_permission_context(app) && !runtime.request_lifecycle.is_requesting
        && !runtime.full_access_saving && !runtime.acp_options_state.pending && !runtime.acp_options_state.native.native_pending() && runtime.acp_options_state.source_pending.is_none();
    shared::with_session_modal(&input, app.current_session_has_started(), base, can_change, source_controls_for(app, runtime), emit, super::send_controls::map)
}
#[cfg(test)]
#[path = "acp_options_ui_refresh_42_tests.rs"]
pub(super) mod ui_refresh_42_tests;

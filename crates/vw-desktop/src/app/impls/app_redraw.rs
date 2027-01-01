use super::{App, Message, is_window_scoped_message, message};
use crate::app::cli_workbench::Event as Workbench;
use crate::app::resource_tabs;
use desktop_workspace::views::project::components::session_actions::Action as SessionAction;
use message::{
    ChatMessage as Chat, GeneralSettingsMessage as General, SettingsMessage, ViewMessage as View,
};

impl App {
    // These handlers explicitly request a redraw on changes. Keep the usual
    // frame when live voice capture/transcription/playback is active.
    pub fn can_preserve_idle_frame(&self, message: &Message) -> bool {
        let mut current = message;
        while let Message::ForWindow(_, inner) = current {
            current = inner;
        }
        let poll = match current {
            Message::GatewayHealthTick | Message::StartupFastPathReady => true,
            #[cfg(target_os = "macos")]
            Message::ChatVideo(event) => matches!(event.as_ref(), crate::app::chat_video::Event::Tick),
            Message::PreviewLspTick => self.preview_state.lsp_progress.is_empty(),
            Message::Settings(msg) => match msg.as_ref() {
                #[cfg(any(unix, windows))]
                SettingsMessage::General(General::InstanceTick) => true,
                SettingsMessage::General(General::TrayTick) => true,
                _ => false,
            },
            Message::Voice(event) => matches!(event.as_ref(), message::voice::Event::HotkeyTick),
            Message::TaskBoard(msg) => matches!(msg.as_ref(), message::TaskBoardMessage::UiTick),
            Message::Terminal(msg) => {
                matches!(msg.as_ref(), message::TerminalMessage::CheckpointWorkspace)
            }
            Message::ShijuAppPreview(event) => {
                matches!(event.as_ref(), crate::app::shiju_apps::preview::Event::CheckProcess)
            }
            Message::View(view) => match view.as_ref() {
                View::WorkBrowserRuntimeTick
                | View::SessionAction(SessionAction::Check)
                | View::ResourceTab(resource_tabs::Event::Sticky(
                    resource_tabs::stickies::Action::Tick,
                )) => true,
                View::PointerMoved(..) => !self.needs_global_pointer_move(),
                _ => false,
            },
            Message::Chat(chat) => matches!(
                chat.as_ref(),
                Chat::AgentStreamDelta(..)
                    | Chat::PlanRunSessionDelta { .. }
                    | Chat::AgentStreamDeltaFlush(_)
                    | Chat::AgentStreamSessionSaveFlush(_)
                    | Chat::AgentStreamSessionDeltaSaved { result: Ok(_), .. }
                    | Chat::SessionSaveAck
                    | Chat::QuestionPollTick
                    | Chat::PermissionPollTick
                    | Chat::TodoPollTick
                    | Chat::McpAppPanelTick
            ),
            Message::CliWorkbench(event) => {
                let inner = match event.as_ref() {
                    Workbench::Terminal(inner) => inner.as_ref(),
                    event => event,
                };
                crate::app::cli_workbench::is_poll_event(inner)
            }
            _ => false,
        };
        poll && !self.voice.chat_active()
            && self.voice.draft.scope.is_none()
            && self.voice.recordings.scope.is_none()
            && self.voice.insertion.pending.is_none()
    }
}

// Called after routing, while the target window owns the App fields. A batch's
// children record their own changes. Polls with data are marked by their handlers.
pub(super) fn record(app: &mut App, message: &Message) {
    match message {
        Message::None
        | Message::Batch(_)
        | Message::AmbientGlowTick
        | Message::FrostedWallpaperReady { .. }
        | Message::GatewayHealthTick
        | Message::StartupFastPathReady
        | Message::StartupSessionsLoaded(..)
        | Message::PreviewLspTick => {}
        Message::Voice(event) if matches!(event.as_ref(), message::voice::Event::HotkeyTick) => {}
        Message::TaskBoard(msg) if matches!(msg.as_ref(), message::TaskBoardMessage::UiTick) => {}
        Message::Terminal(msg)
            if matches!(msg.as_ref(), message::TerminalMessage::CheckpointWorkspace) => {}
        Message::ShijuAppPreview(event)
            if matches!(event.as_ref(), crate::app::shiju_apps::preview::Event::CheckProcess) => {}
        Message::Settings(msg)
            if match msg.as_ref() {
                #[cfg(any(unix, windows))]
                SettingsMessage::General(General::InstanceTick) => true,
                SettingsMessage::General(General::TrayTick) => true,
                _ => false,
            } => {}
        Message::GatewayHealthChecked(results) => {
            if results
                .iter()
                .any(|(key, value)| app.gateway_client_settings.health.get(key) != Some(value))
            {
                app.main_windows.request_all_redraws();
            }
        }
        Message::SessionPinsLoaded(generation, result) => {
            if *generation == app.session_ui_projection.pins_generation
                && result
                    .as_ref()
                    .is_ok_and(|pins| pins.as_ref() != &app.session_ui_projection.pinned)
            {
                app.main_windows.request_all_redraws();
            }
        }
        Message::View(view) => match view.as_ref() {
            View::ActivityAnimationTick
            | View::WorkBrowserRuntimeTick
            | View::SessionAction(SessionAction::Check)
            | View::ResourceTab(resource_tabs::Event::Sticky(
                resource_tabs::stickies::Action::Tick,
            ))
            | View::AutoCheckAppUpdate => {}
            View::PointerMoved(..) => {
                if app.needs_global_pointer_move() {
                    app.request_window_redraw();
                }
            }
            View::WindowFocused(id)
            | View::WindowUnfocused(id)
            | View::WindowResized(id, ..)
            | View::WindowMoved(id, ..) => app.main_windows.request_redraw(*id),
            _ if is_window_scoped_message(message) => app.request_window_redraw(),
            _ => app.main_windows.request_all_redraws(),
        },
        Message::CliWorkbench(event) => {
            let event = match event.as_ref() {
                Workbench::Terminal(inner) => inner.as_ref(),
                event => event,
            };
            if !crate::app::cli_workbench::is_poll_event(event) {
                app.request_window_redraw();
            }
        }
        Message::Chat(chat) => match chat.as_ref() {
            Chat::AgentStreamDelta(..)
            | Chat::AgentStreamDeltaFlush(_)
            | Chat::PlanRunSessionDelta { .. }
            | Chat::AgentStreamSessionSaveFlush(_)
            | Chat::AgentStreamSessionDeltaSaved { result: Ok(_), .. }
            | Chat::SessionSaveAck
            | Chat::QuestionPollTick
            | Chat::PermissionPollTick
            | Chat::McpAppPanelTick => {}
            Chat::QuestionListLoaded(result) => {
                if result.as_ref().is_ok_and(|items| !items.is_empty())
                    || !app.session_state.question_modal_requests.is_empty()
                    || app.session_state.question_modal_request.is_some()
                {
                    app.request_window_redraw();
                }
            }
            Chat::PermissionListLoaded(result) => {
                if result.as_ref().is_ok_and(|items| !items.is_empty())
                    || !app.session_state.permission_modal_requests.is_empty()
                    || app.session_state.permission_modal_request.is_some()
                {
                    app.request_window_redraw();
                }
            }
            Chat::TodoPollTick | Chat::LoadInputPanelTodos => {
                if app.session_state.active_session_id.is_none()
                    && !app.todo_state.chat_todo_items.is_empty()
                {
                    app.request_window_redraw();
                }
            }
            Chat::InputPanelTodosLoaded(session, result) => {
                let previous = &app.todo_state.chat_todo_items;
                let next = result.as_deref().unwrap_or_default();
                if app.session_state.active_session_id.as_ref() == Some(session)
                    && (previous.len() != next.len()
                        || previous.iter().zip(next).any(|(a, b)| {
                            a.id != b.id
                                || a.content != b.content
                                || a.priority != b.priority
                                || a.status != b.status
                        }))
                {
                    app.request_window_redraw();
                }
            }
            _ if is_window_scoped_message(message) => app.request_window_redraw(),
            _ => app.main_windows.request_all_redraws(),
        },
        _ if is_window_scoped_message(message) => app.request_window_redraw(),
        // Shared state (for example a theme change) can affect every window.
        _ => app.main_windows.request_all_redraws(),
    }
}

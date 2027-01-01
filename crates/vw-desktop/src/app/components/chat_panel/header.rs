use crate::app::state::{ChatPanelMode, WorkspaceMode};
use crate::app::{App, Message, message};
use desktop_chat_input::input_panel::usage;
use desktop_chat_view::header::{self as view, HeaderAction, HeaderInput};
use iced::Element;
pub(super) fn show_half_fullscreen_control(_mode: WorkspaceMode) -> bool {
    view::show_half_fullscreen_control()
}

fn input(app: &App) -> HeaderInput<'_> {
    let runtime = app
        .session_state
        .active_session_id
        .as_ref()
        .and_then(|id| app.session_state.session_runtime_states.get(id));
    let chrome = crate::app::theme_catalog::resolve_chrome_style_from_skin(
        app.appearance.active_theme_skin.as_ref(),
        &app.appearance.app_theme,
    );
    let usage_input = crate::app::components::input_panel::usage::input(app);
    HeaderInput {
        active_session_id: app.session_state.active_session_id.clone(),
        sessions: &app.session_state.sessions,
        project_sessions: &app.workspace_state.project_sessions,
        project_path: app.navigation_tabs.project_path.clone(),
        desktop_locale: app.general_settings.desktop_locale,
        chat_panel_mode: app.chat_view.chat_panel_mode == ChatPanelMode::Trajectory,
        fullscreen: app.is_chat_fullscreen(),
        half_fullscreen: app.is_chat_half_fullscreen(),
        show_session_actions_popover: app.popover_visibility.session_actions,
        status_animation_frame: app.status_animation_frame,
        title: super::utils::get_session_title(app),
        usage_percent: usage::get_usage_rate_percent(usage_input),
        usage_details: usage::get_usage_details(usage_input),
        input_limit: usage_input.model.map_or(0, |info| info.input_limit),
        limit_is_default: usage_input.model.is_some_and(|info| info.limit_is_default),
        runtime: (
            runtime.is_some_and(|r| r.request_lifecycle.is_requesting),
            runtime.map(|r| r.request_lifecycle.queue.len()).unwrap_or(0),
            runtime.is_some_and(|r| r.has_unseen_success),
        ),
        now_ms: crate::app::time::now_ms(),
        header_background: chrome.chat_header_bg,
    }
}
fn map(action: HeaderAction) -> Message {
    use message::{ChatMessage as C, ProjectMessage as P, ViewMessage as V};
    match action {
        HeaderAction::None => Message::None,
        HeaderAction::Title(id) => Message::Project(Box::new(P::SessionTitleClicked(id))),
        HeaderAction::Mode(trajectory) => Message::Chat(Box::new(C::ChatPanelModeSelected(if trajectory {
            ChatPanelMode::Trajectory
        } else {
            ChatPanelMode::Conversation
        }))),
        HeaderAction::Fullscreen => Message::Chat(Box::new(C::ToggleFullscreen)),
        HeaderAction::HalfFullscreen => Message::Chat(Box::new(C::ToggleHalfFullscreen)),
        HeaderAction::Usage => Message::View(Box::new(V::OpenUsage)),
        HeaderAction::ToggleActions => Message::View(Box::new(V::ToggleSessionActionsPopover)),
        HeaderAction::ClosePopovers => Message::View(Box::new(V::ClosePopovers)),
        HeaderAction::Rename(id) => Message::Project(Box::new(P::SessionRenamePressed(id))),
        HeaderAction::Archive(id) => Message::Project(Box::new(P::SessionArchivePressed(id))),
        HeaderAction::Delete(id) => Message::Project(Box::new(P::SessionDeletePressed(id))),
        HeaderAction::OpenParent(path, id) => {
            Message::Project(Box::new(P::OpenProjectSessionPressed(path, id)))
        }
        HeaderAction::Compact { session_id, project_path } => {
            Message::Chat(Box::new(C::CompactSessionRequested { session_id, project_path }))
        }
    }
}
pub fn chat_header_view(app: &App) -> Element<'_, Message> {
    let mut input = input(app);
    use crate::app::components::top_bar::{ChatLayout, chat_layout};
    let classic = chat_layout(app) != ChatLayout::Standard;
    if classic {
        input.header_background = None;
    }
    let menu = if input.show_session_actions_popover {
        crate::app::views::project::components::header_menu(
            app,
            view::session_compact_message(&input).is_some(),
        )
    } else {
        None
    };
    let header = view::chat_header_with_glass(
        &input,
        map,
        menu,
        app.main_tabs.active_chat.is_none(),
        (!classic).then_some(&app.appearance.glass_tokens),
    );
    if classic {
        return header;
    }
    let header_bg =
        app.appearance.active_theme_skin.as_ref().and_then(|skin| skin.chat_header_path.as_deref());
    let fit = app
        .appearance
        .active_theme_skin
        .as_ref()
        .map(|skin| {
            crate::app::theme_catalog::PanelImageFit::parse(
                skin.chrome.chat_header_image_fit.as_deref(),
            )
            .unwrap_or_default()
        })
        .unwrap_or_default();
    crate::app::theme_catalog::with_panel_background(header, header_bg, fit)
}
#[cfg(test)]
pub(super) fn return_to_parent_session_pressed(app: &App) -> Option<Message> {
    view::return_to_parent_session_pressed(&input(app)).map(map)
}
#[cfg(test)]
#[path = "header_tests.rs"]
mod header_tests;

use iced::Element;

use crate::app::{App, Message};
use desktop_usage::view_types::UsageModelInfo;

pub mod center;
mod data;
mod layout;
mod raw_modal;
#[cfg(test)]
mod tests;

pub fn view(app: &App) -> Element<'_, Message> {
    if app.usage_center.open { center::view(app) } else { session_view(app) }
}

pub(crate) fn session_view(app: &App) -> Element<'_, Message> {
    let usage_data = data::from_app(app);
    let content = layout::build_usage_view(app, &usage_data);
    if let Some(modal) = raw_modal::view(app) {
        iced::widget::stack![content, modal].into()
    } else {
        content
    }
}

fn view_input<'a>(
    app: &'a App,
    usage_model_info: Option<&'a UsageModelInfo>,
) -> desktop_usage::view_types::ViewInput<'a> {
    let runtime = app.current_session_runtime();
    desktop_usage::view_types::ViewInput {
        desktop_locale: app.general_settings.desktop_locale, usage: &app.chat_view.usage,
        usage_model_info,
        model: app.chat_model_for_send(&runtime).unwrap_or_default(),
        active_session_id: app.session_state.active_session_id.as_ref(),
        session_menu_id: app.workspace_state.session_menu_id.as_ref(), session_menu_anchor: app.workspace_state.session_menu_anchor,
        usage_step_expanded: &app.usage_panel.usage_step_expanded,
        usage_step_raw_loading: &app.usage_panel.usage_step_raw_loading,
        usage_step_raw_payloads: &app.usage_panel.usage_step_raw_payloads,
        step_llm_raw: &app.chat_view.active_session_view_state.step_llm_raw,
        usage_step_raw_modal: app.usage_panel.usage_step_raw_modal.as_ref(),
        last_copied_code_hash: app.clipboard_state.last_copied_code_hash,
    }
}
fn map_message(event: desktop_usage::view_types::Message) -> Message {
    use desktop_usage::view_types::Message as E;
    use crate::app::message::{ProjectMessage as P, ViewMessage as V};
    match event {
        E::SessionRightClicked(id, x, y) => Message::Project(Box::new(P::SessionRightClicked(id, x, y))),
        E::SessionRenamePressed(id) => Message::Project(Box::new(P::SessionRenamePressed(id))),
        E::SessionArchivePressed(id) => Message::Project(Box::new(P::SessionArchivePressed(id))),
        E::SessionDeletePressed(id) => Message::Project(Box::new(P::SessionDeletePressed(id))),
        E::SessionMenuClose => Message::Project(Box::new(P::SessionMenuClose)),
        E::CopyCode(value) => Message::CopyCode(value),
        E::UsageTurnStepRawOpen(turn, index) => Message::View(Box::new(V::UsageTurnStepRawOpen(turn, index))),
        E::UsageTurnStepToggled(turn, index) => Message::View(Box::new(V::UsageTurnStepToggled(turn, index))),
        E::ReplaySessionFromSnapshot(path) => Message::View(Box::new(V::ReplaySessionFromSnapshot(path))),
        E::OpenPathInFinder(path) => Message::View(Box::new(V::OpenPathInFinder(path))),
        E::UsageStepRawClose => Message::View(Box::new(V::UsageStepRawClose)),
    }
}

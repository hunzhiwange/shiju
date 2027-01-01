use super::utils::{current_branch_label, relative_modified_label};
use crate::app::{App, Message, message};
use chrono::Timelike;
use desktop_chat_input::input_panel::starter;
use iced::Element;

pub fn session_loading_placeholder(app: &App) -> Element<'_, Message> {
    desktop_chat_view::empty::session_loading_placeholder(
        crate::app::i18n::I18n::new(app.general_settings.desktop_locale).__("正在恢复会话"),
    )
}
pub fn empty_session_placeholder(app: &App) -> Element<'_, Message> {
    empty_for_pane(app, crate::app::components::input_panel::ComposerPane::active(app))
}

pub(crate) fn empty_for_pane<'a>(
    app: &'a App,
    pane: crate::app::components::input_panel::ComposerPane<'a>,
) -> Element<'a, Message> {
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    #[cfg(not(target_arch = "wasm32"))]
    let name = app.account.active_account().and_then(|a| a.profile()).map(|p| p.name());
    #[cfg(target_arch = "wasm32")]
    let name: Option<&str> = None;
    let scene = pane.scene;
    desktop_chat_view::empty::empty_session_placeholder(
        desktop_chat_view::empty::EmptySessionInput::from_context(
            i18n,
            name,
            chrono::Local::now().hour(),
            pane.git_context(app)
                .then(|| (current_branch_label(app), relative_modified_label(app))),
        ),
        move |compact| {
            starter::scene_selector(i18n, scene, compact, |selected| {
                Message::Chat(Box::new(message::ChatMessage::ComposerSceneSelected(selected)))
            })
        },
    )
}

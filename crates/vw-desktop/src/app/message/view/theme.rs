use super::ViewMessage;
use crate::app::config::SystemSettingsSection;
use crate::app::theme_catalog::config_value_for_theme;
use crate::app::{App, Message, TerminalTheme};
use iced::Task;
use iced_code_editor::theme;

pub fn update(app: &mut App, message: ViewMessage) -> Task<Message> {
    match message {
        ViewMessage::AppThemeSelected(theme) => {
            app.appearance.app_theme = theme.clone();
            desktop_theme::selection::sync_active_custom_theme_id(
                &app.appearance.app_theme,
                &mut app.appearance.active_custom_theme_id,
                &mut app.appearance.active_theme_skin,
            );
            if app.appearance.editor_follow_system_theme {
                let editor_theme = app.effective_editor_theme();
                for tab in
                    crate::app::message::preview::tab::all_documents_mut(&mut app.navigation_tabs)
                {
                    tab.editor.set_theme(editor_theme.clone());
                }
                app.git.git_copy_modal_code_editor.set_theme(theme::from_iced_theme(&editor_theme));
            }

            if app.terminal.theme == TerminalTheme::System {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    app.terminal.apply_app_theme(&app.appearance.app_theme);
                }
            }

            let app_theme = config_value_for_theme(
                &app.appearance.app_theme,
                app.appearance.active_custom_theme_id.as_deref(),
            );
            app.save_system_settings_fields(
                SystemSettingsSection::Theme,
                serde_json::Map::from_iter([("app_theme".into(), app_theme.into())]),
            )
        }
        _ => Task::none(),
    }
}

#[cfg(test)]
#[path = "theme_tests.rs"]
mod theme_tests;

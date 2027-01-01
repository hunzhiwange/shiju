use super::ViewMessage;
use crate::app::config::SystemSettingsSection;
use crate::app::{App, Message};
use config_ui::AppColorScheme;
use iced::{Task, theme::Mode};
use iced_code_editor::theme;

// Iced sets a native window appearance for custom themes. Observe the OS preference
// independently of that override. Iced constructs this stream on its event-loop thread.
pub(crate) fn system_appearance() -> impl iced::futures::Stream<Item = Message> {
    use iced::futures::StreamExt;
    mundy::Preferences::stream(mundy::Interest::ColorScheme).map(|preferences| {
        let mode = match preferences.color_scheme {
            mundy::ColorScheme::Dark => Mode::Dark,
            mundy::ColorScheme::Light => Mode::Light,
            mundy::ColorScheme::NoPreference => Mode::None,
        };
        Message::View(Box::new(ViewMessage::SystemThemeChanged(mode)))
    })
}

pub fn update(app: &mut App, message: ViewMessage) -> Task<Message> {
    match message {
        ViewMessage::AppThemeSelected(theme) => {
            // The quick picker supplies a raw theme without a store ID.
            app.appearance.app_theme = theme;
            desktop_theme::selection::sync_active_custom_theme_id(
                &app.appearance.app_theme,
                &mut app.appearance.active_custom_theme_id,
                &mut app.appearance.active_theme_skin,
            );
            let key = app.appearance.theme_key();
            let mut scheme = app.appearance.color_scheme;
            if scheme.is_some()
                && scheme != Some(AppColorScheme::System)
                && let Some(pair) = desktop_theme::theme_pair(&key)
            {
                scheme = Some(if key == pair.dark {
                    AppColorScheme::Dark
                } else {
                    AppColorScheme::Light
                });
            }
            if !app.appearance.apply_app_theme(
                &key,
                scheme,
                desktop_theme::theme_store_from_home().as_ref(),
            ) {
                app.appearance.adapt_selected_theme();
            }
            save_selection(app)
        }
        ViewMessage::SystemThemeChanged(mode) => {
            if app.appearance.system_mode_changed(mode) {
                sync_followers(app.appearance.editor_follow_system_theme, app);
                return app.sync_appearance_runtime();
            }
            Task::none()
        }
        _ => Task::none(),
    }
}

pub(crate) fn sync_followers(update_editors: bool, app: &mut App) {
    if update_editors {
        let editor_theme = app.effective_editor_theme();
        let sync_editor = |navigation: &mut desktop_navigation::panel::tabs::State,
                           git: &mut desktop_git_ui::state::State| {
            for tab in crate::app::message::preview::tab::all_documents_mut(navigation) {
                tab.editor.set_theme(editor_theme.clone());
            }
            git.git_copy_modal_code_editor.set_theme(theme::from_iced_theme(&editor_theme));
        };
        sync_editor(&mut app.navigation_tabs, &mut app.git);
        #[cfg(not(target_arch = "wasm32"))]
        for window in app.main_windows.inactive_mut() {
            sync_editor(&mut window.navigation_tabs, &mut window.git);
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let sync_terminal = |terminal: &mut crate::app::TerminalState| {
            if terminal.theme == crate::app::TerminalTheme::System {
                terminal.apply_app_theme(&app.appearance.app_theme);
            }
        };
        sync_terminal(&mut app.terminal);
        for window in app.main_windows.inactive_mut() {
            sync_terminal(&mut window.terminal);
        }
    }
}

pub(crate) fn save_selection(app: &mut App) -> Task<Message> {
    sync_followers(app.appearance.editor_follow_system_theme, app);
    let mut fields =
        serde_json::Map::from_iter([("app_theme".into(), app.appearance.theme_key().into())]);
    if let Some(scheme) = app.appearance.color_scheme {
        fields.insert("app_color_scheme".into(), serde_json::json!(scheme));
    }
    let save = app.save_system_settings_fields(SystemSettingsSection::Theme, fields);
    let sync = app.sync_appearance_runtime();
    match (save.units(), sync.units()) {
        (_, 0) => save,
        (0, _) => sync,
        _ => Task::batch([save, sync]),
    }
}

#[cfg(test)]
#[path = "theme_tests.rs"]
mod theme_tests;

use super::{ViewMessage, update};
use crate::app::components::editor::Editor;
use crate::app::theme_catalog::{
    ThemeAssets, ThemeChrome, ThemeDefinition, ThemePaletteHex, ThemeStore, config_value_for_theme,
    set_test_themes_root, to_iced_theme,
};
use crate::app::{App, PreviewTab};
#[cfg(not(target_arch = "wasm32"))]
use crate::app::{
    Message,
    config::{drive_system_settings_patch, with_editor_settings_gateway},
};
use iced::{Theme, widget::Id};
#[cfg(not(target_arch = "wasm32"))]
use serde_json::json;

fn test_app() -> App {
    App::new().0
}

fn preview_tab(path: &str, content: &str) -> PreviewTab {
    PreviewTab {
        path: path.to_string(),
        standalone_project_root: None,
        title: path.rsplit('/').next().unwrap_or(path).to_string(),
        content: content.to_string(),
        is_dirty: false,
        truncated: false,
        read_only: false,
        auto_save_revision: 0,
        editor: Editor::new(content, "text"),
        scroll_id: Id::unique(),
        #[cfg(not(target_arch = "wasm32"))]
        lsp_server_key: None,
        #[cfg(not(target_arch = "wasm32"))]
        lsp_uri: None,
        #[cfg(not(target_arch = "wasm32"))]
        lsp_language_id: None,
    }
}

#[test]
fn test_module_is_wired() {
    let module = std::hint::black_box(module_path!());

    assert!(module.ends_with("theme_tests"));
}

#[test]
fn app_theme_selected_updates_theme_when_editor_is_independent() {
    let mut app = test_app();
    app.appearance.app_theme = Theme::Light;
    app.appearance.editor_theme = Theme::Light;
    app.appearance.editor_follow_system_theme = false;

    let _ = update(&mut app, ViewMessage::AppThemeSelected(Theme::Dark));

    assert_eq!(app.appearance.app_theme.to_string(), Theme::Dark.to_string());
    assert_eq!(app.appearance.editor_theme.to_string(), Theme::Light.to_string());
    assert_eq!(app.effective_editor_theme().to_string(), Theme::Light.to_string());
}

#[test]
fn app_theme_selected_changes_effective_editor_theme_when_following_system() {
    let mut app = test_app();
    app.appearance.app_theme = Theme::Light;
    app.appearance.editor_theme = Theme::Light;
    app.appearance.editor_follow_system_theme = true;

    let _ = update(&mut app, ViewMessage::AppThemeSelected(Theme::Dark));

    assert_eq!(app.appearance.app_theme.to_string(), Theme::Dark.to_string());
    assert_eq!(app.effective_editor_theme().to_string(), Theme::Dark.to_string());
}

#[test]
fn app_theme_selected_with_preview_tabs_preserves_editor_data() {
    let mut app = test_app();
    app.appearance.app_theme = Theme::Light;
    app.appearance.editor_follow_system_theme = true;
    app.navigation_tabs.preview_tabs = vec![
        preview_tab("/tmp/first.txt", "first content"),
        preview_tab("/tmp/second.txt", "second content"),
    ];

    let _ = update(&mut app, ViewMessage::AppThemeSelected(Theme::Dark));

    assert_eq!(app.appearance.app_theme.to_string(), Theme::Dark.to_string());
    assert_eq!(app.navigation_tabs.preview_tabs[0].path, "/tmp/first.txt");
    assert_eq!(app.navigation_tabs.preview_tabs[0].editor.content(), "first content");
    assert_eq!(app.navigation_tabs.preview_tabs[1].path, "/tmp/second.txt");
    assert_eq!(app.navigation_tabs.preview_tabs[1].editor.content(), "second content");
}

#[test]
fn unrelated_view_message_leaves_theme_state_unchanged() {
    let mut app = test_app();
    app.appearance.app_theme = Theme::Dark;
    app.appearance.editor_theme = Theme::Light;
    app.appearance.editor_follow_system_theme = false;

    let _ = update(&mut app, ViewMessage::ToggleSettingsPanel);

    assert_eq!(app.appearance.app_theme.to_string(), Theme::Dark.to_string());
    assert_eq!(app.appearance.editor_theme.to_string(), Theme::Light.to_string());
    assert!(!app.appearance.editor_follow_system_theme);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn app_theme_selected_replaces_previous_custom_skin_and_persists_new_id() {
    let definition = ThemeDefinition {
        id: "mint-night".to_string(),
        name: "Mint Night".to_string(),
        tagline: None,
        palette: ThemePaletteHex {
            background: "#0b1220".to_string(),
            text: "#e2e8f0".to_string(),
            primary: "#34d399".to_string(),
            success: "#22c55e".to_string(),
            warning: "#f59e0b".to_string(),
            danger: "#ef4444".to_string(),
        },
        assets: ThemeAssets::default(),
        chrome: ThemeChrome {
            panel_bg: Some("#101820".to_string()),
            input_bg: Some("#162028".to_string()),
            ..ThemeChrome::default()
        },
        icons: Default::default(),
    };
    let light_definition = ThemeDefinition {
        id: "light-preset".to_string(),
        name: "Light Preset".to_string(),
        palette: ThemePaletteHex {
            background: "#f8f7f3".to_string(),
            text: "#182a4a".to_string(),
            ..definition.palette.clone()
        },
        chrome: ThemeChrome {
            panel_bg: Some("#ffffff".to_string()),
            input_bg: Some("#ffffff".to_string()),
            ..ThemeChrome::default()
        },
        ..definition.clone()
    };
    let theme = to_iced_theme(&definition).expect("convert");
    assert_eq!(config_value_for_theme(&theme, Some("mint-night")), "custom:mint-night");
    assert_eq!(config_value_for_theme(&Theme::Dark, None), "Dark");

    let temp = tempfile::tempdir().expect("tempdir");
    let store = ThemeStore::new(temp.path());
    store.save(&definition).expect("save theme for persist lookup");
    store.save(&light_definition).expect("save previous theme");
    set_test_themes_root(Some(temp.path().to_path_buf()));

    with_editor_settings_gateway(|mut app, requests, responses| {
        app.appearance.app_theme =
            to_iced_theme(&light_definition).expect("convert previous theme");
        app.appearance.active_custom_theme_id = Some(light_definition.id.clone());
        crate::app::theme_catalog::sync_active_theme_skin(&mut app);
        let save = app.update(Message::View(Box::new(ViewMessage::AppThemeSelected(theme.clone()))));

        assert!(matches!(app.appearance.app_theme, Theme::Custom(_)));
        assert_eq!(app.appearance.app_theme.to_string(), "Mint Night");
        assert_eq!(app.appearance.app_theme.palette(), theme.palette());
        assert_eq!(app.appearance.active_custom_theme_id.as_deref(), Some("mint-night"));
        let skin = app.appearance.active_theme_skin.as_ref().expect("active custom skin");
        assert_eq!(skin.theme_id, definition.id);
        assert_eq!(skin.chrome.panel_bg, definition.chrome.panel_bg);
        assert_eq!(skin.chrome.input_bg, definition.chrome.input_bg);

        let saved = drive_system_settings_patch(
            save,
            &requests,
            &responses,
            json!({"app_theme": "custom:mint-night"}),
            Some("{}"),
            || {},
        );
        assert!(matches!(&saved, Message::SystemSettingsSaved(_, _, Ok(()))));
        assert_eq!(app.update(saved).units(), 0);

        let _ = app.update(Message::View(Box::new(ViewMessage::AppThemeSelected(Theme::Dark))));
        assert!(app.appearance.active_custom_theme_id.is_none());
        assert!(app.appearance.active_theme_skin.is_none());
    });

    set_test_themes_root(None);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn theme_selection_does_not_wait_for_system_settings_gateway() {
    with_editor_settings_gateway(|mut app, requests, responses| {
        let select =
            |app: &mut App, theme| app.update(Message::View(Box::new(ViewMessage::AppThemeSelected(theme))));
        app.appearance.app_theme = Theme::Light;
        let task = select(&mut app, Theme::Dark);

        assert_eq!(app.appearance.app_theme, Theme::Dark);
        assert!(
            matches!(requests.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)),
            "theme selection contacted the Gateway before returning its Iced task"
        );

        let saved = drive_system_settings_patch(
            task,
            &requests,
            &responses,
            json!({"app_theme": "Dark"}),
            Some("{}"),
            || {
                assert_eq!(select(&mut app, Theme::Dracula).units(), 0);
                assert_eq!(select(&mut app, Theme::Light).units(), 0);
                assert_eq!(app.appearance.app_theme, Theme::Light);
            },
        );
        assert!(matches!(&saved, Message::SystemSettingsSaved(_, _, Ok(()))));
        let idle = app.desktop_preferences_persistence.wait_for_idle().unwrap();
        let last = app.update(saved);
        assert!(!*idle.borrow());
        let saved = drive_system_settings_patch(
            last,
            &requests,
            &responses,
            json!({"app_theme": "Light"}),
            Some("{}"),
            || {},
        );
        assert!(matches!(&saved, Message::SystemSettingsSaved(_, _, Ok(()))));
        assert_eq!(app.update(saved).units(), 0);
        assert!(*idle.borrow());
        assert_eq!(app.appearance.app_theme, Theme::Light);
        assert!(requests.try_recv().is_err());
    });
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn following_system_saves_the_preference_once_and_reacts_without_saving_again() {
    use crate::app::message::{SettingsMessage, settings::ThemesMessage};
    use config_ui::AppColorScheme;
    use iced::theme::Mode;

    let root = tempfile::tempdir().unwrap();
    set_test_themes_root(Some(root.path().to_owned()));
    with_editor_settings_gateway(|mut app, requests, responses| {
        app.appearance.app_theme = Theme::Light;
        app.appearance.active_custom_theme_id = None;
        app.appearance.system_mode = Mode::Light;
        let task = app.update(Message::Settings(Box::new(SettingsMessage::Themes(
            ThemesMessage::SelectScheme(AppColorScheme::System),
        ))));
        let saved = drive_system_settings_patch(
            task,
            &requests,
            &responses,
            json!({"app_theme": "Light", "app_color_scheme": "system"}),
            Some("{}"),
            || {},
        );
        assert_eq!(app.update(saved).units(), 0);
        let change = update(&mut app, ViewMessage::SystemThemeChanged(Mode::Dark));
        assert_eq!(change.units(), 0);
        assert_eq!(app.appearance.app_theme, Theme::Dark);
        assert_eq!(app.appearance.selected_scheme(), AppColorScheme::System);
        assert!(requests.try_recv().is_err());
    });
    set_test_themes_root(None);
}

use super::*;
use crate::app::state::SecuritySettingsTab;
fn test_app() -> App { App::new().0 }
#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "multi_thread")]
async fn settings_tabs_core_appearance_autonomy() {
    use super::super::system_settings_common::tab_appearance_tests;
    use crate::app::i18n::I18n;
    use crate::app::message::settings::SettingsMessage;

    tab_appearance_tests::run(
        concat!(module_path!(), "::settings_tabs_core_appearance_autonomy"),
        test_app,
        |scene, app| {
            app.navigation_panels.security_autonomy_active = true;
            app.security_settings.active_tab = crate::app::state::SecuritySettingsTab::Bash;
            let i18n = I18n::new(app.general_settings.desktop_locale);
            use super::super::system_settings_security::{SECURITY_TABS, view};
            use desktop_settings_security::system_settings_security::security_tab_label;
            let labels: Vec<_> = AUTONOMY_TABS.iter().map(|tab| i18n.__(tab.label))
                .chain(SECURITY_TABS.iter().map(|tab| security_tab_label(app.general_settings.desktop_locale, tab.tab)))
                .collect();
            assert_eq!(labels.len(), 4);
            assert!(matches!(
                scene.check(app, view(app), &labels, labels.len() - 1),
                SettingsMessage::SecurityTabSelected(SecuritySettingsTab::Audit)
            ));
        },
    )
    .await;
}

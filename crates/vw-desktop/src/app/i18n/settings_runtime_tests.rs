use config_ui::DesktopLocale;
#[test]
fn desktop_i18n_settings_runtime_views_follow_locale() {
    use crate::app::components::{
        system_settings_observability as observability,
        system_settings_security as security,
    };
    use crate::app::{
        App,
        state::SecuritySettingsTab,
    };
    use iced::advanced::widget::Tree;
    let mut app = App::new().0;
    for locale in [
        DesktopLocale::SimplifiedChinese,
        DesktopLocale::TraditionalChinese,
        DesktopLocale::English,
    ] {
        app.general_settings.desktop_locale = locale;
        app.navigation_panels.security_autonomy_active = true;
        std::hint::black_box(Tree::new(security::view(&app).as_widget()));
        app.navigation_panels.security_autonomy_active = false;
        for tab in [
            SecuritySettingsTab::Bash,
            SecuritySettingsTab::SandboxAndResources,
            SecuritySettingsTab::Audit,
        ] {
            app.security_settings.active_tab = tab;
            let element = security::view(&app);
            std::hint::black_box(Tree::new(element.as_widget()));
        }
        std::hint::black_box(Tree::new(observability::view(&app).as_widget()));
        assert!(super::settings_security::help(locale).contains("\"security\""));
        assert!(super::settings_runtime::observability_help(locale).contains("\"observability\""));
    }
}

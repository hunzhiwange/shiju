use config_ui::DesktopLocale;

#[test]
fn desktop_i18n_settings_models_search_matches_locale_stable_ids_and_chinese_navigation() {
    use crate::app::state::ModelConfigTab;
    use crate::app::{
        App,
        components::system_settings_search::{SystemSettingsSearchTarget, catalog},
    };
    let mut app = App::new().0;
    for locale in [
        DesktopLocale::SimplifiedChinese,
        DesktopLocale::TraditionalChinese,
        DesktopLocale::English,
    ] {
        app.general_settings.desktop_locale = locale;
        let entries = catalog(&app);
        let multimodal = entries
            .iter()
            .find(|entry| {
                entry.target == SystemSettingsSearchTarget::Models(ModelConfigTab::Multimodal)
            })
            .unwrap();
        assert!(multimodal.matches("multimodal"));
        assert!(multimodal.matches("多模态"));
        assert!(multimodal.matches(multimodal.label));
    }
}

#[test]
fn desktop_i18n_settings_models_builds_current_pages_in_all_locales() {
    use crate::app::{
        App,
        components::{
            system_settings_gateway,
            system_settings_gateway_client, system_settings_models,
            system_settings_network, system_settings_providers,
        },
    };
    use iced::advanced::widget::Tree;
    let mut app = App::new().0;
    for locale in [
        DesktopLocale::SimplifiedChinese,
        DesktopLocale::TraditionalChinese,
        DesktopLocale::English,
    ] {
        app.general_settings.desktop_locale = locale;
        for view in [
            system_settings_models::main_view(&app),
            system_settings_gateway::view(&app),
            system_settings_gateway_client::view(&app),
            system_settings_network::view(&app),
            system_settings_providers::connected::view(&app),
        ] {
            let _tree = Tree::new(view.as_widget());
        }
    }
}

#[test]
fn desktop_i18n_settings_models_save_waits_for_gateway_acknowledgment() {
    use crate::app::{
        App,
        message::settings::{self, SettingsMessage},
    };
    let mut app = App::new().0;
    let raw = "服务返回 {} raw-error";
    let _task = settings::update(
        &mut app,
        SettingsMessage::AgentConfigSaved { tag: "gateway", result: Err(raw.into()) },
    );
    assert!(
        app.gateway_settings
            .save_error
            .as_ref()
            .unwrap()
            .display(DesktopLocale::English)
            .ends_with(raw)
    );
}

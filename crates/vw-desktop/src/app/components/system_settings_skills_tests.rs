use super::*;
use crate::app::{App, Message};

fn test_app() -> App {
    App::new().0
}

#[tokio::test(flavor = "multi_thread")]
async fn settings_tabs_capabilities_appearance_skills() {
    use crate::app::components::system_settings_common::tab_appearance_tests;
    use crate::app::message::settings::SettingsMessage;
    use crate::app::state::SkillsDirectoryScope;

    tab_appearance_tests::run(
        concat!(module_path!(), "::settings_tabs_capabilities_appearance_skills"),
        test_app,
        |scene, app| {
            app.skills_settings.active_tab = SkillsSettingsTab::Skills;
            app.skills_settings.save_error = Some("fixture skills error".into());
            let locale = app.general_settings.desktop_locale;

            let scope = scene.click(view(app), tr(locale, "全局目录"));
            assert!(matches!(
                scope,
                SettingsMessage::SkillsDirectoryScopeChanged(SkillsDirectoryScope::Global)
            ));
            let _ = app.update(Message::Settings(Box::new(scope)));

            let tab = scene.check(
                app,
                view(app),
                &["技能", "顺序", "系统配置"].map(|label| tr(locale, label)),
                1,
            );
            assert!(matches!(
                tab,
                SettingsMessage::SkillsTabChanged(SkillsSettingsTab::DiscoveryOrder)
            ));
            let _ = app.update(Message::Settings(Box::new(tab)));
            assert_eq!(app.skills_settings.directory_scope, SkillsDirectoryScope::Global);
            let labels = scene.labels(view(app));
            assert!(labels.contains(tr(locale, "发现顺序")));
            assert!(labels.contains("fixture skills error"));
        },
    )
    .await;
}

use crate::app::account::{
    AccountIdentity, AccountOrigin, AccountRepository, SecretSkey, VerifiedAccount,
};
use crate::app::message::ShijuAppsMessage;
use crate::app::shiju_apps::{ShijuAppsLoadState, ShijuAppsTab};
use crate::app::{App, Message, Screen};

fn repository(secret: &str, company_id: &str) -> AccountRepository {
    let mut repository = AccountRepository::default();
    repository.upsert_verified(
        VerifiedAccount::from_parts(
            AccountIdentity::new(company_id, "示例公司", "founder", "active").unwrap(),
            SecretSkey::new(secret).unwrap(),
        ),
        AccountOrigin::BrowserLogin,
    );
    repository
}

#[test]
fn shiju_apps_open_loads_mine_through_gateway() {
    let _ = desktop_session::session_gateway::gateway_shiju_app_catalog_async;
    let _ = desktop_session::session_gateway::gateway_shiju_apps_async;
    let _ = desktop_session::session_gateway::gateway_shiju_app_prepare_launch_async;
    let (mut app, _) = App::new();
    app.account.replace_repository(repository("account-secret", "company-1"));

    let _task = app.update(Message::ShijuApps(Box::new(ShijuAppsMessage::Open)));

    assert_eq!(app.navigation_tabs.screen, Screen::ShijuApps);
    assert_eq!(app.shiju_apps.tab, ShijuAppsTab::Mine);
    assert_eq!(app.shiju_apps.account_id.as_deref(), Some("company-1"));
    assert!(matches!(app.shiju_apps.mine, ShijuAppsLoadState::Loading { .. }));
    let tabs = app.navigation_tabs.open_tabs.iter().filter(|tab| tab.id == "shiju_apps").collect::<Vec<_>>();
    assert_eq!(tabs.len(), 1);
    assert_eq!(tabs[0].title, "识矩应用");
    assert_eq!(tabs[0].screen, Screen::ShijuApps);
}

#[test]
fn switching_windows_and_reselecting_apps_preserves_preview_until_tab_close() {
    use crate::app::shiju_apps::preview;
    use crate::app::state::window_state::MainWindowState;

    let (mut app, _) = App::new();
    let first = iced::window::Id::unique();
    let second = iced::window::Id::unique();
    app.register_primary_window(first);
    super::open_shiju_apps_tab(&mut app);
    app.shiju_app_preview = Some(preview::Preview::new(
        gateway_shiju_app::ShijuAppLaunchDto {
            installation_id: "example".into(),
            name: "Example".into(),
            runtime_url: String::new(),
            runtime_set_cookie: String::new(),
        },
        1,
        "example".into(),
        None,
    ));
    app.insert_secondary_window(second, MainWindowState::for_new_window(&app));
    assert!(app.swap_in_window(second));
    assert!(app.shiju_app_preview.is_none());
    let _ = preview::sync(&mut app);
    assert!(app.swap_in_window(first));
    let _ = super::update(&mut app, ShijuAppsMessage::Open);
    assert!(app.shiju_app_preview.is_some());

    app.navigation_tabs.open_tabs.retain(|tab| tab.id != super::SHIJU_APPS_TAB_ID);
    let _ = preview::sync(&mut app);
    assert!(app.shiju_app_preview.is_none());
}

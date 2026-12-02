//! Authorization center requests through the scoped management SDK.

#[path = "agent_apps_auth_actions.rs"]
pub(in crate::app) mod actions;
pub(in crate::app) mod binding;
#[path = "agent_apps_auth_browser.rs"]
pub(in crate::app) mod browser;
pub(in crate::app) mod flow;

use crate::app::{App, Message, message::SettingsMessage};
use browser::LinkAction;
use iced::Task;


pub use desktop_provider_apps::auth::Event;

pub(crate) fn message(event: Event) -> Message {
    Message::Settings(SettingsMessage::AgentAppsAuth(event))
}

pub(crate) fn update(app: &mut App, event: Event) -> Task<Message> {
    let endpoint = crate::app::gateway_client_endpoint();
    update_at(app, event, endpoint)
}

pub(in crate::app) fn is_visible(app: &App) -> bool {
    use desktop_ui_controls::settings_navigation::{SystemTab, ThirdPartyPage};

    let authorization = app.apps_catalog.third_party_page == ThirdPartyPage::Authorization;
    if app.navigation_panels.show_system_settings {
        let tab = app.navigation_panels.system_settings_tab;
        tab == SystemTab::Auth || (tab == SystemTab::Apps && authorization)
    } else {
        authorization
            && crate::app::components::third_party_settings::is_visible(app)
            && !crate::app::views::usage::center::is_visible(app)
    }
}

pub(in crate::app) fn update_at(
    app: &mut App,
    event: Event,
    endpoint: gateway_endpoint::GatewayEndpoint,
) -> Task<Message> {
    use desktop_provider_apps::auth::{
        binding::{Effects, Origin},
        controller,
    };
    let origin = Origin {
        visible_apps: crate::app::components::third_party_settings::is_visible(app),
        visible_auth: is_visible(app),
        provider_generation: app.app_providers.generation,
        provider_scope: app.app_providers.scope.as_ref(),
        form: app.app_providers.form.as_ref(),
        project_path: &app.navigation_tabs.project_path,
        token: &app.apps_catalog.token,
        host: &app.apps_catalog.host,
        catalog_generation: app.apps_catalog.generation,
    };
    let mut notice = None;
    let mut effects = Effects::default();
    let task = controller::update(
        &mut app.agent_apps_auth,
        &mut notice,
        &mut effects,
        origin,
        app.apps_catalog.context.as_ref(),
        &NativePorts,
        event,
        endpoint,
    )
    .map(message);
    if effects.opened {
        app.apps_catalog.third_party_page = desktop_ui_controls::settings_navigation::ThirdPartyPage::Authorization;
        app.navigation_panels.system_settings_help_tab = None;
    }
    if effects.saved {
        app.app_providers.usage.clear();
    }
    if let Some(provider_id) = effects.bound_codex_provider
        && let Some(snapshot) = app.app_providers.snapshot.as_mut()
        && let Some(row) = snapshot.catalog.rows.iter_mut().find(|row| row.provider.id == provider_id)
    {
        row.isolated_launch_only = true;
    }
    let feedback = match notice {
        Some(desktop_provider_apps::Notice::Error(_)) if effects.preference_failed =>
            app.show_localized_toast(crate::app::state::ToastKind::Error, browser::PREFERENCE_ERROR, vec![]),
        Some(desktop_provider_apps::Notice::Error(text)) => app.show_error_toast(desktop_i18n::I18n::new(app.general_settings.desktop_locale).__(&text).to_owned()),
        Some(desktop_provider_apps::Notice::Success(text)) => app.show_success_toast(desktop_i18n::I18n::new(app.general_settings.desktop_locale).__(&text).to_owned()),
        None => Task::none(),
    };
    Task::batch([task, feedback])
}
struct NativePorts;
impl desktop_provider_apps::auth::controller::Ports for NativePorts {
    fn store_preference(&self, open: bool) -> Result<(), &'static str> {
        browser::store_preference(open)
    }
    fn deliver(&self, action: LinkAction, url: &reqwest::Url) -> Result<(), &'static str> {
        browser::deliver(action, url)
    }
    fn connect_auth(
        &self,
        client: vw_gateway_client::GatewayClient,
    ) -> impl std::future::Future<Output = Result<local_app_auth::Credentials, String>> + Send + 'static
    {
        crate::app::components::system_settings_apps::local::connect_auth(client)
    }
}

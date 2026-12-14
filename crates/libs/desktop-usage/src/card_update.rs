use crate::apps_usage_cards::{Event, QueryContext, Scope, Target, read};
use crate::Identity;
use gateway_endpoint::GatewayEndpoint;
use iced::Task;
use vw_gateway_client::GatewayClient;
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Apps,
    Other,
}
pub struct Providers<'a> {
    pub scope: &'a Option<desktop_provider_apps::Scope>,
    pub snapshot: &'a Option<desktop_provider_apps::state::list::Snapshot>,
    pub generation: u64,
    pub usage: &'a mut Cards,
}
pub struct Catalog<'a> {
    pub host: &'a str,
    pub token: &'a str,
    pub generation: u64,
}
pub struct Input<'a> {
    pub project_id: &'a Option<String>,
    pub project_path: &'a Option<String>,
    pub app_providers: Providers<'a>,
    pub apps_catalog: Catalog<'a>,
    pub show_system_settings: bool,
    pub system_settings_tab: Tab,
    pub endpoint: GatewayEndpoint,
    pub error: Option<String>,
}
impl Input<'_> {
    fn show_error_toast(&mut self, text: impl Into<String>) -> Task<Event> {
        self.error = Some(text.into());
        Task::none()
    }
}
#[derive(Clone, Debug, Default)]
pub struct Cards {
    pub data: crate::apps_usage_cards::Cards,
    pub settings: crate::apps_usage_settings::Editor,
}
impl std::ops::Deref for Cards {
    type Target = crate::apps_usage_cards::Cards;
    fn deref(&self) -> &Self::Target {
        &self.data
    }
}
impl std::ops::DerefMut for Cards {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.data
    }
}
impl Cards {
    pub fn clear(&mut self) {
        self.data.clear();
        self.settings.clear();
    }
    fn select_scope(&mut self, scope: &Scope) {
        if self.data.scope.as_ref() != Some(scope) {
            self.clear();
            self.data.scope = Some(scope.clone());
        }
    }
}
pub struct ScopeInput<'a> {
    pub project_id: &'a Option<String>,
    pub project_path: &'a Option<String>,
    pub app_providers: ProviderScope<'a>,
    pub apps_catalog: Catalog<'a>,
}
pub struct ProviderScope<'a> {
    pub scope: &'a Option<desktop_provider_apps::Scope>,
    pub generation: u64,
}
pub fn scope(app: &Input<'_>, endpoint: &GatewayEndpoint) -> Option<Scope> {
    resolve_scope(
        &ScopeInput {
            project_id: app.project_id,
            project_path: app.project_path,
            app_providers: ProviderScope {
                scope: app.app_providers.scope,
                generation: app.app_providers.generation,
            },
            apps_catalog: Catalog {
                host: app.apps_catalog.host,
                token: app.apps_catalog.token,
                generation: app.apps_catalog.generation,
            },
        },
        endpoint,
    )
}
pub fn resolve_scope(
    app: &ScopeInput<'_>,
    endpoint: &GatewayEndpoint,
) -> Option<Scope> {
    let endpoint = Identity::from(endpoint);
    let project = vw_api_transport::local_settings_project(app.project_id.as_deref()).into();
    let host = "desktop-local".to_owned();
    Some(Scope {
        endpoint,
        project,
        host,
        provider_generation: app.app_providers.generation,
        catalog_generation: app.apps_catalog.generation,
    })
}

pub fn update(app: &mut Input<'_>, event: Event) -> Task<Event> {
    update_at(app, event, app.endpoint.clone())
}

fn update_at(app: &mut Input<'_>, event: Event, endpoint: GatewayEndpoint) -> Task<Event> {
    let target = match &event {
        Event::Read(target)
        | Event::Refresh(target, _)
        | Event::ToggleDetails(target, _)
        | Event::Finished(target, ..) => target,
    };
    let completed = matches!(event, Event::Finished(..));
    if !completed && (!app.show_system_settings || app.system_settings_tab != Tab::Apps) {
        return Task::none();
    }
    let Some(scope) = scope(app, &endpoint) else {
        return if matches!(event, Event::Read(_) | Event::Refresh(..)) {
            app.show_error_toast("网关不可用，请刷新后重试")
        } else {
            Task::none()
        };
    };
    let Target::Provider(app_id, id) = target;
    if app.app_providers.scope.as_ref().is_none_or(|scope| scope.app != *app_id)
        || !app.app_providers.snapshot.as_ref().is_some_and(|snapshot| {
            snapshot.catalog.rows.iter().any(|row| row.provider.id == *id)
        })
    {
        return Task::none();
    }
    let cards = &mut *app.app_providers.usage;
    let token = app.apps_catalog.token.trim();
    let (target, refresh) = match event {
        Event::Read(target) => (target, None),
        Event::Refresh(target, provider) => (target, Some(provider)),
        Event::Finished(target, expected, ticket, result) => {
            if scope == expected && cards.scope.as_ref() == Some(&scope) {
                cards.finish(&target, ticket, result);
            }
            return Task::none();
        }
        Event::ToggleDetails(target, provider) => {
            cards.toggle_details(&scope, &target, provider);
            return Task::none();
        }
    };

    if cards.refreshing(&scope) {
        return Task::none();
    }
    let Ok(client) = GatewayClient::new(endpoint) else {
        return app.show_error_toast("无法建立额度查询连接");
    };
    cards.select_scope(&scope);
    let ticket = cards.begin(target.clone());
    if let Some(entry) = cards.entries.get_mut(&target) {
        entry.refreshing.clone_from(&refresh);
    }
    let context = QueryContext {
        project: scope.project.clone(),
        host: scope.host.clone(),
        token: token.into(),
    };
    let requested = target.clone();
    Task::perform(
        async move { read(&client, &context, &requested, refresh.as_deref()).await },
        move |result| Event::Finished(target.clone(), scope.clone(), ticket, result),
    )
}
